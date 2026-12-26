// SPDX-License-Identifier: MIT
// Tool Library… (CamToolLibraryDialog.hpp).
#include "CamToolLibraryDialog.hpp"
#include "CamMachinesShared.hpp"
#include "CamToolEditor.hpp"

#include <algorithm>
#include <exception>
#include <optional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QMimeData>
#include <QDialogButtonBox>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QFont>
#include <functional>
#include <tuple>
#include <QJsonArray>
#include <QFormLayout>
#include <QFileInfo>
#include <QHash>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMap>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QRegularExpression>
#include <QSet>
#include <QSignalBlocker>
#include <QSplitter>
#include <QStackedWidget>
#include <QComboBox>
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
// Machines and Tools' copied tools on the clipboard (CamToolTable.cpp).
QString toolsMime() { return QStringLiteral("application/x-mitcad-cam-tools"); }
} // namespace

namespace {

// The tree's nodes.
constexpr int kNodeKind = Qt::UserRole;
constexpr int kNodeLibrary = Qt::UserRole + 1;
constexpr int kNodeId = Qt::UserRole + 2;
// The table's rows: their index in m_rows (column 0), the value a column
// sorts by (kSortRole, CamMachinesShared.hpp) and the tool's kind.
constexpr int kRowIndex = Qt::UserRole;

enum Column { ColNumber, ColName, ColKind, ColDiameter, ColFlutes, ColFluteLength, ColStickOut, ColMaterial, ColStatus };

QString tr(const char* text) { return QCoreApplication::translate("mitcad", text); }

QString fieldLabel(const QString& field) {
  static const QList<std::pair<const char*, const char*>> labels = {
      {"name", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Name")},
      {"shape", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Kind")},
      {"diameter", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Diameter")},
      {"shank_diameter", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Shank Diameter")},
      {"flute_length", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Flute Length")},
      {"flutes", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Flutes")},
      {"neck", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Neck")},
      {"tool_material", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Tool Material")},
      {"catalog", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Catalog")},
      {"holder", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Holder")},
      {"length", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Stick-Out")},
      {"cutting", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Speeds and Feeds")},
      {"insert", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Insert")},
      {"other", QT_TRANSLATE_NOOP("mitcad::CamToolLibraryDialog", "Other Values")}};
  for (const auto& [key, label] : labels) {
    if (field == QLatin1String(key)) {
      return CamToolLibraryDialog::tr(label);
    }
  }
  return field;
}

QString statusText(const QString& status) {
  if (status == QStringLiteral("crib_only")) {
    return tr("Crib only");
  }
  if (status == QStringLiteral("up_to_date")) {
    return tr("Up to date");
  }
  if (status == QStringLiteral("library_changed")) {
    return tr("Library changed");
  }
  if (status == QStringLiteral("library_tool_gone")) {
    return tr("Library tool gone");
  }
  if (status == QStringLiteral("same")) {
    return tr("Same as crib");
  }
  if (status == QStringLiteral("crib_changed")) {
    return tr("Crib changed");
  }
  if (status == QStringLiteral("not_in_crib")) {
    return tr("Not in crib");
  }
  return status;
}

QString materialText(const QString& material) {
  if (material == QStringLiteral("hss")) {
    return tr("HSS");
  }
  if (material == QStringLiteral("cobalt")) {
    return tr("Cobalt");
  }
  if (material == QStringLiteral("carbide")) {
    return tr("Carbide");
  }
  if (material == QStringLiteral("insert")) {
    return tr("Insert");
  }
  return material;
}

// A tool of the table, sorted by a column's value (10 mm after 9 mm),
// else its text.
class Row : public QTreeWidgetItem {
public:
  using QTreeWidgetItem::QTreeWidgetItem;

  bool operator<(const QTreeWidgetItem& other) const override {
    const int column = treeWidget() != nullptr ? treeWidget()->sortColumn() : 0;
    const QVariant mine = data(column, kSortRole);
    const QVariant theirs = other.data(column, kSortRole);
    if (mine.isValid() != theirs.isValid()) {
      return mine.isValid();
    }
    if (mine.isValid() && mine.toDouble() != theirs.toDouble()) {
      return mine.toDouble() < theirs.toDouble();
    }
    return QString::localeAwareCompare(text(column), other.text(column)) < 0;
  }
};

// A stored tool as `cam_tool_put` and `cam_tool_shape` take it: a router
// bit's values out of its `bit`, including legacy tools' geometry.
QJsonObject asInput(QJsonObject tool) {
  tool.remove(QStringLiteral("source"));
  tool.remove(QStringLiteral("own"));
  QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
  if (shape.contains(QStringLiteral("bit"))) {
    const QJsonObject bit = shape.take(QStringLiteral("bit")).toObject();
    for (const char* key : {"profile", "radius", "angle", "quirk", "tip_diameter", "bearing", "points"}) {
      if (bit.contains(QLatin1String(key))) {
        shape.insert(QLatin1String(key), bit.value(QLatin1String(key)));
      }
    }
    tool.insert(QStringLiteral("shape"), shape);
  }
  // An insert as `cam_tool_put` takes it: its codes and what was typed
  // over them (the angles and the nose radius the codes give are read
  // from them again).
  if (tool.contains(QStringLiteral("insert"))) {
    const QJsonObject kept = tool.value(QStringLiteral("insert")).toObject();
    const QJsonObject typed = kept.value(QStringLiteral("typed")).toObject();
    QJsonObject insert;
    for (const char* key : {"insert", "holder"}) {
      if (!text(kept, key).isEmpty()) {
        insert.insert(QLatin1String(key), kept.value(QLatin1String(key)));
      }
    }
    for (const char* key : {"tip_angle", "approach_angle", "hand"}) {
      if (typed.contains(QLatin1String(key))) {
        insert.insert(QLatin1String(key), typed.value(QLatin1String(key)));
      }
    }
    tool.insert(QStringLiteral("insert"), insert);
    if (!text(kept, "insert").isEmpty() && !typed.contains(QStringLiteral("nose_radius"))) {
      shape.remove(QStringLiteral("nose_radius"));
      tool.insert(QStringLiteral("shape"), shape);
    }
  }
  if (tool.value(QStringLiteral("number")).toInt() < 1) {
    tool.insert(QStringLiteral("number"), 1);
  }
  return tool;
}

// An id for a new library from its name: "Shop library" -> "shop-library".
QString idFromName(const QString& name) {
  QString id = name.toLower();
  id.replace(QRegularExpression(QStringLiteral("[^a-z0-9_-]+")), QStringLiteral("-"));
  id = id.mid(0, 48);
  while (id.startsWith(QLatin1Char('-'))) {
    id.remove(0, 1);
  }
  while (id.endsWith(QLatin1Char('-'))) {
    id.chop(1);
  }
  return id.isEmpty() ? QStringLiteral("library") : id;
}

} // namespace

CamToolLibraryDialog::CamToolLibraryDialog(CamMachinesDialog::Host host, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("camToolLibraryDialog"));
  setWindowTitle(tr("Tool Library"));
  resize(1120, 700);

  auto* splitter = new QSplitter(Qt::Horizontal);
  splitter->setChildrenCollapsible(false);

  // The tree: standard libraries, tool cribs, the design's machines.
  auto* left = new QWidget;
  auto* leftLayout = new QVBoxLayout(left);
  leftLayout->setContentsMargins(0, 0, 0, 0);
  m_tree = new QTreeWidget;
  m_tree->setObjectName(QStringLiteral("camToolLibraryTree"));
  panel::setCompactIndentation(m_tree, panel::Indent::GroupedList);
  m_tree->setHeaderHidden(true);
  m_tree->setAcceptDrops(true);
  m_tree->viewport()->installEventFilter(this);
  leftLayout->addWidget(m_tree, 1);
  auto* libraryButtons = new QHBoxLayout;
  m_newLibrary = new QPushButton(tr("New Library…"));
  m_newLibrary->setObjectName(QStringLiteral("camToolLibraryNew"));
  m_newLibrary->setToolTip(tr("Makes an empty standard library in your library folder or the project's"));
  m_renameLibrary = new QPushButton(tr("Rename…"));
  m_renameLibrary->setObjectName(QStringLiteral("camToolLibraryRename"));
  m_deleteLibrary = new QPushButton(tr("Delete"));
  m_deleteLibrary->setObjectName(QStringLiteral("camToolLibraryDelete"));
  m_deleteLibrary->setToolTip(tr("Deletes the standard library; tool cribs keep the tools they took from it"));
  libraryButtons->addWidget(m_newLibrary);
  libraryButtons->addWidget(m_renameLibrary);
  libraryButtons->addWidget(m_deleteLibrary);
  leftLayout->addLayout(libraryButtons);
  // Getting started: the cribs' tools into a library, tools from a file.
  auto* helperButtons = new QHBoxLayout;
  m_fromCribs = new QPushButton(tr("Build from Cribs…"));
  m_fromCribs->setObjectName(QStringLiteral("camToolLibraryFromCribs"));
  m_fromCribs->setToolTip(
      tr("Makes library tools of your machines' tools, each once, and links them; nothing cuts differently"));
  m_importTools = new QPushButton(tr("Import Tools…"));
  m_importTools->setObjectName(QStringLiteral("camToolLibraryImport"));
  m_importTools->setToolTip(tr("Adds a file's tools (JSON, a .tools file, a tools or machine file) to the library shown"));
  helperButtons->addWidget(m_fromCribs);
  helperButtons->addWidget(m_importTools);
  leftLayout->addLayout(helperButtons);
  splitter->addWidget(left);

  // The node's tools.
  auto* right = new QWidget;
  auto* rightLayout = new QVBoxLayout(right);
  rightLayout->setContentsMargins(0, 0, 0, 0);
  m_heading = new QLabel;
  m_heading->setObjectName(QStringLiteral("camToolLibraryHeading"));
  QFont bold = m_heading->font();
  bold.setBold(true);
  m_heading->setFont(bold);
  rightLayout->addWidget(m_heading);
  auto* filters = new QHBoxLayout;
  m_kindFilter = new QComboBox;
  m_kindFilter->setObjectName(QStringLiteral("camToolLibraryKind"));
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("camToolLibrarySearch"));
  m_search->setPlaceholderText(tr("Search"));
  m_search->setClearButtonEnabled(true);
  m_count = new QLabel;
  filters->addWidget(new QLabel(tr("Kind")));
  filters->addWidget(m_kindFilter);
  filters->addWidget(m_search, 1);
  filters->addWidget(m_count);
  rightLayout->addLayout(filters);
  m_table = new QTreeWidget;
  m_table->setObjectName(QStringLiteral("camToolLibraryTable"));
  panel::setCompactIndentation(m_table, panel::Indent::Flat);
  m_table->setRootIsDecorated(false);
  m_table->setAlternatingRowColors(true);
  m_table->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_table->setSortingEnabled(true);
  m_table->setDragDropMode(QAbstractItemView::DragOnly);
  // Copy and Paste (and the right-click menu): tools into a machine of
  // This Design.
  m_table->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_table, &QWidget::customContextMenuRequested, this, &CamToolLibraryDialog::tableMenu);
  auto* copyAction = new QAction(tr("Copy"), this);
  copyAction->setShortcut(QKeySequence::Copy);
  copyAction->setShortcutContext(Qt::WidgetWithChildrenShortcut);
  connect(copyAction, &QAction::triggered, this, &CamToolLibraryDialog::copyTools);
  addAction(copyAction);
  auto* pasteAction = new QAction(tr("Paste"), this);
  pasteAction->setShortcut(QKeySequence::Paste);
  pasteAction->setShortcutContext(Qt::WidgetWithChildrenShortcut);
  connect(pasteAction, &QAction::triggered, this, &CamToolLibraryDialog::pasteTools);
  addAction(pasteAction);
  m_table->setHeaderLabels({tr("Number"), tr("Name"), tr("Kind"), tr("Diameter"), tr("Flutes"), tr("Flute Length"),
                            tr("Stick-Out"), tr("Material"), tr("Status")});
  m_table->header()->setSectionResizeMode(QHeaderView::Interactive);
  m_table->setColumnWidth(ColNumber, 60);
  m_table->setColumnWidth(ColName, 220);
  m_table->setColumnWidth(ColKind, 140);
  m_table->setColumnWidth(ColMaterial, 80);
  m_table->setColumnWidth(ColStatus, 200);
  rightLayout->addWidget(m_table, 3);
  auto* lower = new QHBoxLayout;
  m_pictures = new QStackedWidget;
  m_picture = new CamToolPicture;
  m_insertPicture = new CamInsertPicture;
  m_insertPicture->setMinimumSize(m_picture->minimumSize());
  m_pictures->addWidget(m_picture);
  m_pictures->addWidget(m_insertPicture);
  m_details = new QLabel;
  m_details->setObjectName(QStringLiteral("camToolLibraryDetails"));
  m_details->setWordWrap(true);
  m_details->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_details->setTextInteractionFlags(Qt::TextSelectableByMouse);
  lower->addWidget(m_pictures);
  lower->addWidget(m_details, 1);
  rightLayout->addLayout(lower, 1);

  auto* buttons = new QHBoxLayout;
  const auto button = [&buttons](const char* name, const QString& text, const QString& tip) {
    auto* b = new QPushButton(text);
    b->setObjectName(QString::fromLatin1(name));
    b->setToolTip(tip);
    buttons->addWidget(b);
    return b;
  };
  m_newTool = button("camToolLibraryNewTool", tr("New Tool…"), tr("Adds a tool to the standard library"));
  m_editTool = button("camToolLibraryEditTool", tr("Edit Tool…"), tr("Edits the tool"));
  m_duplicateTool =
      button("camToolLibraryDuplicate", tr("Duplicate"), tr("Adds a copy of each selected tool to the library"));
  m_deleteTool = button("camToolLibraryDeleteTool", tr("Delete Tool"), tr("Deletes the selected tools from the library"));
  m_addToCrib = button("camToolLibraryAddToCrib", tr("Add to Crib"),
                       tr("Adds the selected tools to a machine's tool crib with a number; also by dragging them "
                          "onto the crib"));
  m_addMenu = new QMenu(m_addToCrib);
  m_addToCrib->setMenu(m_addMenu);
  m_update = button("camToolLibraryUpdate", tr("Update from Library…"),
                    tr("Shows what changed in the library tools and updates the crib when you agree"));
  m_back = button("camToolLibraryBack", tr("Back to Library Value"),
                  tr("Gives a value the tool keeps as its own back to its library tool"));
  m_backMenu = new QMenu(m_back);
  m_back->setMenu(m_backMenu);
  m_remove = button("camToolLibraryRemove", tr("Remove from Crib"), tr("Takes the selected tools out of the crib"));
  m_updateDesign = button("camToolLibraryUpdateDesign", tr("Update from Crib…"),
                          tr("Shows what changed in the crib and updates the design's tools when you agree"));
  // The machine tool table's jobs (ML2: what Machines and Tools did).
  m_machineTools = button("camToolLibraryMachineTools", tr("Tools"),
                          tr("Duplicate, copy, paste, copy or move to another machine, renumber, import and export"));
  m_machineToolsMenu = new QMenu(m_machineTools);
  m_machineToolsMenu->setObjectName(QStringLiteral("camToolLibraryMachineToolsMenu"));
  connect(m_machineToolsMenu, &QMenu::aboutToShow, this, [this] { fillMachineToolsMenu(m_machineToolsMenu); });
  m_machineTools->setMenu(m_machineToolsMenu);
  buttons->addStretch(1);
  rightLayout->addLayout(buttons);
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("camToolLibraryStatus"));
  m_status->setWordWrap(true);
  rightLayout->addWidget(m_status);
  splitter->addWidget(right);
  splitter->setStretchFactor(1, 1);
  splitter->setSizes({260, 860});

  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  auto* layout = new QVBoxLayout(this);
  layout->addWidget(splitter, 1);
  layout->addWidget(close);

  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  // Return in the search or the table opens nothing by itself.
  for (QPushButton* b : findChildren<QPushButton*>()) {
    b->setAutoDefault(false);
    b->setDefault(false);
  }
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this] { showNode(); });
  connect(m_table, &QTreeWidget::itemSelectionChanged, this, [this] {
    showDetails();
    updateButtons();
  });
  connect(m_table, &QTreeWidget::itemDoubleClicked, this, [this] {
    if (m_shown.kind == QStringLiteral("library")) {
      editTool();
    } else if (m_shown.kind == QStringLiteral("crib")) {
      editCribTool();
    } else if (m_shown.kind == QStringLiteral("design")) {
      editDesignTool();
    }
  });
  connect(m_kindFilter, &QComboBox::currentIndexChanged, this, [this] { filterTools(); });
  connect(m_search, &QLineEdit::textChanged, this, [this] { filterTools(); });
  connect(m_newLibrary, &QPushButton::clicked, this, [this] { newLibrary(); });
  connect(m_renameLibrary, &QPushButton::clicked, this, [this] { renameLibrary(); });
  connect(m_deleteLibrary, &QPushButton::clicked, this, [this] { deleteLibrary(); });
  connect(m_fromCribs, &QPushButton::clicked, this, [this] { buildFromCribs(); });
  connect(m_importTools, &QPushButton::clicked, this, [this] { importTools(); });
  connect(m_newTool, &QPushButton::clicked, this, [this] { newTool(); });
  connect(m_editTool, &QPushButton::clicked, this, [this] {
    if (m_shown.kind == QStringLiteral("library")) {
      editTool();
    } else if (m_shown.kind == QStringLiteral("design")) {
      editDesignTool();
    } else {
      editCribTool();
    }
  });
  connect(m_duplicateTool, &QPushButton::clicked, this, [this] { duplicateTools(); });
  connect(m_deleteTool, &QPushButton::clicked, this, [this] { deleteTools(); });
  connect(m_addMenu, &QMenu::aboutToShow, this, [this] { fillAddMenu(); });
  connect(m_update, &QPushButton::clicked, this, [this] { updateFromLibrary(); });
  connect(m_backMenu, &QMenu::aboutToShow, this, [this] { fillBackMenu(); });
  connect(m_remove, &QPushButton::clicked, this, [this] { removeFromCrib(); });
  connect(m_updateDesign, &QPushButton::clicked, this, [this] { updateDesign(); });

  refresh();
}

// ---------------------------------------------------------------------------
// Reading

QJsonObject CamToolLibraryDialog::ask(QJsonObject query, bool withProject) const {
  if (withProject && !m_host.projectFolder.isEmpty()) {
    query.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  try {
    return m_host.query(query).toObject();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM tool library: %1 not read: %2")
                             .arg(query.value(QStringLiteral("query")).toString(), QString::fromUtf8(e.what()));
    return {};
  }
}

QJsonObject CamToolLibraryDialog::inPlace(QJsonObject object, const QString& library) const {
  object.insert(QStringLiteral("library"), library);
  if (!m_host.projectFolder.isEmpty()) {
    object.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  return object;
}

void CamToolLibraryDialog::refresh() {
  const Node keep = m_shown.kind.isEmpty() ? currentNode() : m_shown;
  m_libraries = ask({{QStringLiteral("query"), QStringLiteral("cam_tool_libraries")}}, true)
                    .value(QStringLiteral("libraries"))
                    .toArray();
  m_cribs = QJsonArray();
  for (const QJsonValue& value : ask({{QStringLiteral("query"), QStringLiteral("cam_library")}}, true)
                                     .value(QStringLiteral("machines"))
                                     .toArray()) {
    const QString library = text(value.toObject(), "library");
    if (library == QStringLiteral("user") || library == QStringLiteral("project")) {
      m_cribs.append(value);
    }
  }
  m_designMachines = m_host.design ? ask({{QStringLiteral("query"), QStringLiteral("cam_machines")}}, false)
                                         .value(QStringLiteral("machines"))
                                         .toArray()
                                   : QJsonArray();
  fillTree(keep);
}

CamToolLibraryDialog::Node CamToolLibraryDialog::currentNode() const {
  const QTreeWidgetItem* item = m_tree->currentItem();
  if (item == nullptr) {
    return {};
  }
  return {item->data(0, kNodeKind).toString(), item->data(0, kNodeLibrary).toString(),
          item->data(0, kNodeId).toString()};
}

QJsonObject CamToolLibraryDialog::libraryJson(const QString& library, const QString& id) const {
  for (const QJsonValue& value : m_libraries) {
    const QJsonObject entry = value.toObject();
    if (text(entry, "library") == library && text(entry, "id") == id) {
      return entry;
    }
  }
  return {};
}

QString CamToolLibraryDialog::libraryName(const QString& library, const QString& id) const {
  const QJsonObject entry = libraryJson(library, id);
  return entry.isEmpty() ? id : text(entry, "name");
}

QString CamToolLibraryDialog::cribName(const QString& library, const QString& id) const {
  for (const QJsonValue& value : m_cribs) {
    const QJsonObject entry = value.toObject();
    if (text(entry, "library") == library && text(entry, "id") == id) {
      return text(entry, "name").isEmpty() ? id : text(entry, "name");
    }
  }
  return id;
}

void CamToolLibraryDialog::fillTree(const Node& keep) {
  const QSignalBlocker blocker(m_tree);
  m_tree->clear();
  const auto heading = [this](const QString& label) {
    auto* item = new QTreeWidgetItem(m_tree, {label});
    QFont font = item->font(0);
    font.setBold(true);
    item->setFont(0, font);
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
    return item;
  };
  const auto place = [](const QString& library) {
    return library == QStringLiteral("project") ? QStringLiteral("  (%1)").arg(tr("this project")) : QString();
  };
  QTreeWidgetItem* select = nullptr;
  QTreeWidgetItem* first = nullptr;
  const auto add = [&](QTreeWidgetItem* parent, const QString& label, const Node& node, const QString& tip) {
    auto* item = new QTreeWidgetItem(parent, {label});
    item->setData(0, kNodeKind, node.kind);
    item->setData(0, kNodeLibrary, node.library);
    item->setData(0, kNodeId, node.id);
    item->setToolTip(0, tip);
    if (node.kind == keep.kind && node.library == keep.library && node.id == keep.id) {
      select = item;
    }
    if (first == nullptr) {
      first = item;
    }
  };
  QTreeWidgetItem* standard = heading(tr("Standard Libraries"));
  for (const QJsonValue& value : m_libraries) {
    const QJsonObject entry = value.toObject();
    add(standard,
        QStringLiteral("%1%2").arg(text(entry, "name"), place(text(entry, "library"))),
        {QStringLiteral("library"), text(entry, "library"), text(entry, "id")},
        tr("%1 tools, version %2\n%3")
            .arg(entry.value(QStringLiteral("tools")).toArray().size())
            .arg(entry.value(QStringLiteral("version")).toInt())
            .arg(text(entry, "path")));
  }
  QTreeWidgetItem* cribs = heading(tr("Tool Cribs"));
  for (const QJsonValue& value : m_cribs) {
    const QJsonObject entry = value.toObject();
    add(cribs,
        QStringLiteral("%1%2").arg(text(entry, "name").isEmpty() ? text(entry, "id") : text(entry, "name"),
                                   place(text(entry, "library"))),
        {QStringLiteral("crib"), text(entry, "library"), text(entry, "id")},
        tr("%1 tools, version %2\n%3")
            .arg(entry.value(QStringLiteral("tools")).toInt())
            .arg(entry.value(QStringLiteral("version")).toInt())
            .arg(text(entry, "path")));
  }
  if (m_host.design) {
    QTreeWidgetItem* design = heading(tr("This Design"));
    for (const QJsonValue& value : m_designMachines) {
      const QJsonObject machine = value.toObject();
      const QString name = text(machine.value(QStringLiteral("machine")).toObject(), "name");
      add(design, name.isEmpty() ? text(machine, "id") : name, {QStringLiteral("design"), QString(), text(machine, "id")},
          tr("The design's copy of the machine and its tools"));
    }
  }
  m_tree->expandAll();
  m_tree->setCurrentItem(select != nullptr ? select : (first != nullptr ? first : standard));
  showNode();
}

void CamToolLibraryDialog::showNode() {
  const Node node = currentNode();
  const bool switched = node.kind != m_shown.kind || node.library != m_shown.library || node.id != m_shown.id;
  if (switched) {
    m_select.clear();
    m_selectIds.clear();
  }
  m_shown = node;
  m_rows = QJsonArray();
  m_cribMachine = QJsonObject();
  m_cribVersion = 0;
  m_cribLathe = false;
  if (node.kind == QStringLiteral("library")) {
    const QJsonObject entry = libraryJson(node.library, node.id);
    m_heading->setText(tr("%1: a standard library, %2 tools").arg(text(entry, "name")).arg(
        entry.value(QStringLiteral("tools")).toArray().size()));
    for (const QJsonValue& value : entry.value(QStringLiteral("tools")).toArray()) {
      m_rows.append(value);
    }
  } else if (node.kind == QStringLiteral("crib")) {
    const QJsonObject read = ask(inPlace({{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                                          {QStringLiteral("id"), node.id}},
                                         node.library),
                                 false);
    m_cribMachine = read.value(QStringLiteral("machine")).toObject();
    m_cribLathe = isLathe(m_cribMachine.value(QStringLiteral("machine")).toObject());
    const QJsonObject changes = ask(inPlace({{QStringLiteral("query"), QStringLiteral("cam_crib_changes")},
                                             {QStringLiteral("machine"), node.id}},
                                            node.library),
                                    false);
    m_cribVersion = changes.value(QStringLiteral("version")).toInt(read.value(QStringLiteral("version")).toInt());
    QHash<int, QJsonObject> byNumber;
    for (const QJsonValue& value : changes.value(QStringLiteral("tools")).toArray()) {
      byNumber.insert(value.toObject().value(QStringLiteral("number")).toInt(), value.toObject());
    }
    for (const QJsonValue& value : toolsOf(m_cribMachine)) {
      const QJsonObject tool = value.toObject();
      m_rows.append(QJsonObject{{QStringLiteral("tool"), tool},
                                {QStringLiteral("change"), byNumber.value(tool.value(QStringLiteral("number")).toInt())}});
    }
    m_heading->setText(tr("%1: the machine's tool crib, %2 tools").arg(cribName(node.library, node.id)).arg(m_rows.size()));
  } else if (node.kind == QStringLiteral("design")) {
    QJsonObject machine;
    for (const QJsonValue& value : m_designMachines) {
      if (text(value.toObject(), "id") == node.id) {
        machine = value.toObject();
      }
    }
    const QJsonObject changes = ask({{QStringLiteral("query"), QStringLiteral("cam_design_tool_changes")},
                                     {QStringLiteral("machine"), node.id}},
                                    true);
    QHash<int, QJsonObject> byNumber;
    for (const QJsonValue& value : changes.value(QStringLiteral("tools")).toArray()) {
      byNumber.insert(value.toObject().value(QStringLiteral("number")).toInt(), value.toObject());
    }
    for (const QJsonValue& value : toolsOf(machine)) {
      const QJsonObject tool = value.toObject();
      m_rows.append(QJsonObject{{QStringLiteral("tool"), tool},
                                {QStringLiteral("change"), byNumber.value(tool.value(QStringLiteral("number")).toInt())}});
    }
    const QJsonObject crib = changes.value(QStringLiteral("crib")).toObject();
    const QString name = text(machine.value(QStringLiteral("machine")).toObject(), "name");
    m_heading->setText(crib.isEmpty()
                           ? tr("%1: this design's own tools (Edit Tool changes them here only); its library machine "
                                "is not there to compare with")
                                 .arg(name)
                           : tr("%1: this design's own tools (Edit Tool changes them here only), compared with the "
                                "crib %2")
                                 .arg(name, cribName(text(crib, "library"), text(crib, "id"))));
  } else {
    m_heading->setText(tr("Choose a standard library, a tool crib or a machine of the design."));
  }
  if (switched) {
    qInfo().noquote() << QStringLiteral("CAM tool library shows: %1 %2 %3, %4 tools")
                             .arg(node.kind, node.library, node.id)
                             .arg(m_rows.size());
  }
  fillTable();
}

void CamToolLibraryDialog::fillTable() {
  const bool library = m_shown.kind == QStringLiteral("library");
  const bool design = m_shown.kind == QStringLiteral("design");
  {
    const QSignalBlocker blocker(m_table);
    m_table->setSortingEnabled(false);
    m_table->clear();
    m_table->headerItem()->setText(ColStatus, library ? tr("Version") : tr("Status"));
    m_table->setColumnHidden(ColNumber, library);
    QStringList kinds;
    for (int i = 0; i < m_rows.size(); ++i) {
      const QJsonObject row = m_rows.at(i).toObject();
      const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
      const QJsonObject change = row.value(QStringLiteral("change")).toObject();
      const QString kind = text(tool.value(QStringLiteral("shape")).toObject(), "kind");
      auto* item = new Row(m_table);
      item->setData(0, kRowIndex, i);
      item->setData(0, kShapeRole, kind);
      const int number = tool.value(QStringLiteral("number")).toInt();
      if (!library) {
        item->setText(ColNumber, QString::number(number));
        item->setData(ColNumber, kSortRole, number);
      }
      item->setText(ColName, text(tool, "name"));
      item->setText(ColKind, shapeName(kind));
      const auto length = [&](int column, const char* key) {
        if (tool.contains(QLatin1String(key))) {
          const double mm = numberOf(tool, key);
          item->setText(column, m_host.lengthText ? m_host.lengthText(mm) : plain(mm));
          item->setData(column, kSortRole, mm);
        }
      };
      length(ColDiameter, "diameter");
      length(ColFluteLength, "flute_length");
      length(ColStickOut, "length");
      if (!latheKinds().contains(kind) && tool.contains(QStringLiteral("flutes"))) {
        item->setText(ColFlutes, QString::number(tool.value(QStringLiteral("flutes")).toInt()));
        item->setData(ColFlutes, kSortRole, tool.value(QStringLiteral("flutes")).toInt());
      }
      item->setText(ColMaterial, materialText(text(tool, "tool_material")));
      if (library) {
        item->setText(ColStatus, QString::number(row.value(QStringLiteral("version")).toInt()));
        item->setData(ColStatus, kSortRole, row.value(QStringLiteral("version")).toInt());
      } else {
        QString status = statusText(text(change, "status"));
        if (!design && !tool.value(QStringLiteral("own")).toArray().isEmpty()) {
          status = tr("%1, own values").arg(status);
        }
        item->setText(ColStatus, status);
      }
      if (!kinds.contains(kind)) {
        kinds << kind;
      }
      const bool selectIt = library ? m_selectIds.contains(text(row, "id")) : m_select.contains(number);
      item->setSelected(selectIt);
    }
    m_table->setSortingEnabled(true);
    m_table->sortByColumn(library ? ColName : ColNumber, Qt::AscendingOrder);
    // The kinds shown, "All kinds" first; the choice kept where it can be.
    const QString chosen = m_kindFilter->currentData().toString();
    const QSignalBlocker kindBlocker(m_kindFilter);
    m_kindFilter->clear();
    m_kindFilter->addItem(tr("All kinds"), QString());
    std::sort(kinds.begin(), kinds.end(),
              [](const QString& a, const QString& b) { return QString::localeAwareCompare(shapeName(a), shapeName(b)) < 0; });
    for (const QString& kind : kinds) {
      m_kindFilter->addItem(shapeName(kind), kind);
    }
    m_kindFilter->setCurrentIndex(std::max(0, m_kindFilter->findData(chosen)));
  }
  m_select.clear();
  m_selectIds.clear();
  filterTools();
  if (m_table->selectedItems().isEmpty() && m_table->topLevelItemCount() > 0) {
    m_table->setCurrentItem(m_table->topLevelItem(0));
  } else if (!m_table->selectedItems().isEmpty()) {
    m_table->setCurrentItem(m_table->selectedItems().first(), 0, QItemSelectionModel::NoUpdate);
    m_table->scrollToItem(m_table->selectedItems().first());
  }
  showDetails();
  updateButtons();
}

void CamToolLibraryDialog::filterTools() {
  const QString kind = m_kindFilter->currentData().toString();
  const QString search = withPlainSpaces(m_search->text()).trimmed(); // "6 mm" as typed finds the sizes shown
  int shown = 0;
  for (int i = 0; i < m_table->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = m_table->topLevelItem(i);
    bool match = kind.isEmpty() || item->data(0, kShapeRole).toString() == kind;
    if (match && !search.isEmpty()) {
      match = false;
      for (int column = 0; column < m_table->columnCount(); ++column) {
        if (withPlainSpaces(item->text(column)).contains(search, Qt::CaseInsensitive)) {
          match = true;
          break;
        }
      }
    }
    item->setHidden(!match);
    shown += match ? 1 : 0;
  }
  const int all = m_table->topLevelItemCount();
  m_count->setText(shown == all ? tr("%n tool(s)", nullptr, all) : tr("%1 of %2 tools").arg(shown).arg(all));
}

QList<int> CamToolLibraryDialog::selectedRows() const {
  QList<int> rows;
  for (int i = 0; i < m_table->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* item = m_table->topLevelItem(i);
    if (item->isSelected() && !item->isHidden()) {
      rows << item->data(0, kRowIndex).toInt();
    }
  }
  if (rows.isEmpty() && currentRow() >= 0) {
    rows << currentRow();
  }
  return rows;
}

int CamToolLibraryDialog::currentRow() const {
  const QTreeWidgetItem* item = m_table->currentItem();
  return item != nullptr && !item->isHidden() ? item->data(0, kRowIndex).toInt() : -1;
}

void CamToolLibraryDialog::showDetails() {
  const int index = currentRow();
  if (index < 0 || index >= m_rows.size()) {
    m_details->clear();
    m_picture->setProfile({}, 0.0);
    m_pictures->setCurrentWidget(m_picture);
    return;
  }
  const QJsonObject row = m_rows.at(index).toObject();
  const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
  const QJsonObject change = row.value(QStringLiteral("change")).toObject();
  const QString kind = text(tool.value(QStringLiteral("shape")).toObject(), "kind");
  QStringList lines;
  const int number = tool.value(QStringLiteral("number")).toInt();
  lines << (m_shown.kind == QStringLiteral("library") ? text(tool, "name") : toolLabel(number, text(tool, "name")));
  lines << QStringLiteral("%1: %2").arg(fieldLabel(QStringLiteral("shape")),
                                        valueText(QStringLiteral("shape"), tool.value(QStringLiteral("shape"))));
  for (const char* key : {"neck", "insert", "holder", "catalog", "cutting"}) {
    if (tool.contains(QLatin1String(key))) {
      lines << QStringLiteral("%1: %2").arg(fieldLabel(QLatin1String(key)),
                                            valueText(QLatin1String(key), tool.value(QLatin1String(key))));
    }
  }
  if (m_shown.kind == QStringLiteral("library")) {
    lines << tr("Version %1 (id %2)").arg(row.value(QStringLiteral("version")).toInt()).arg(text(row, "id"));
  } else if (m_shown.kind == QStringLiteral("crib")) {
    const QJsonObject source = tool.value(QStringLiteral("source")).toObject();
    const QString status = text(change, "status");
    if (source.isEmpty()) {
      lines << tr("Crib only: not from a standard library.");
    } else if (status == QStringLiteral("library_tool_gone")) {
      lines << tr("From %1: that library tool is gone; this tool works on as it is.")
                   .arg(libraryName(text(source, "library"), text(source, "file")));
    } else {
      lines << tr("From %1, version %2 (the library's is %3).")
                   .arg(libraryName(text(source, "library"), text(source, "file")))
                   .arg(source.value(QStringLiteral("version")).toInt())
                   .arg(change.value(QStringLiteral("library_version")).toInt());
    }
    QStringList own;
    for (const QJsonValue& field : tool.value(QStringLiteral("own")).toArray()) {
      own << fieldLabel(field.toString());
    }
    if (!own.isEmpty()) {
      lines << tr("Its own values: %1").arg(own.join(QStringLiteral(", ")));
    }
    if (status == QStringLiteral("library_changed")) {
      QStringList changed;
      for (const QJsonValue& value : change.value(QStringLiteral("changes")).toArray()) {
        if (!value.toObject().value(QStringLiteral("own")).toBool()) {
          changed << fieldLabel(text(value.toObject(), "field"));
        }
      }
      lines << tr("Changed in the library: %1").arg(changed.join(QStringLiteral(", ")));
    }
  } else if (m_shown.kind == QStringLiteral("design")) {
    lines << statusText(text(change, "status"));
    QStringList used;
    for (const QJsonValue& value : change.value(QStringLiteral("used_by")).toArray()) {
      used << text(value.toObject(), "name");
    }
    lines << (used.isEmpty() ? tr("No operation cuts with it.") : tr("Used by: %1").arg(used.join(QStringLiteral(", "))));
  }
  m_details->setText(lines.join(QLatin1Char('\n')));
  // The picture, as in Edit Tool: the model's outline of the tool, for a
  // turning tool or boring bar its insert on its holder; none for the
  // other lathe tools, an insert not described and what cannot be had.
  QList<QPointF> profile;
  QJsonObject insert;
  if (!latheKinds().contains(kind) || tool.contains(QStringLiteral("insert"))) {
    const QJsonObject shape =
        ask({{QStringLiteral("query"), QStringLiteral("cam_tool_shape")}, {QStringLiteral("tool"), asInput(tool)}}, false);
    for (const QJsonValue& point : shape.value(QStringLiteral("profile")).toArray()) {
      profile << QPointF(point.toArray().at(0).toDouble(), point.toArray().at(1).toDouble());
    }
    insert = shape.value(QStringLiteral("outline")).toObject();
  }
  m_picture->setProfile(profile, numberOf(tool, "flute_length"));
  m_insertPicture->setOutline(insert);
  m_pictures->setCurrentWidget(insert.isEmpty() ? static_cast<QWidget*>(m_picture) : m_insertPicture);
}

void CamToolLibraryDialog::updateButtons() {
  const bool library = m_shown.kind == QStringLiteral("library");
  const bool crib = m_shown.kind == QStringLiteral("crib");
  const bool design = m_shown.kind == QStringLiteral("design");
  const bool any = !selectedRows().isEmpty();
  const bool one = selectedRows().size() == 1;
  m_renameLibrary->setEnabled(library);
  m_deleteLibrary->setEnabled(library);
  m_importTools->setEnabled(library);
  for (QPushButton* b : {m_newTool, m_duplicateTool, m_deleteTool, m_addToCrib}) {
    b->setVisible(library);
  }
  m_editTool->setVisible(library || crib || design);
  for (QPushButton* b : {m_update, m_back, m_remove}) {
    b->setVisible(crib);
  }
  m_updateDesign->setVisible(design);
  m_machineTools->setVisible(crib || design);
  m_editTool->setEnabled(one);
  m_duplicateTool->setEnabled(any);
  m_deleteTool->setEnabled(any);
  m_addToCrib->setEnabled(any && !m_cribs.isEmpty());
  m_remove->setEnabled(any);
  bool changed = false;
  bool own = false;
  for (int index : selectedRows()) {
    const QJsonObject row = m_rows.at(index).toObject();
    changed = changed || text(row.value(QStringLiteral("change")).toObject(), "status") == QStringLiteral("library_changed");
    own = own || !row.value(QStringLiteral("tool")).toObject().value(QStringLiteral("own")).toArray().isEmpty();
  }
  bool anyChanged = false;
  bool anyCribChanged = false;
  for (const QJsonValue& value : m_rows) {
    const QString status = text(value.toObject().value(QStringLiteral("change")).toObject(), "status");
    anyChanged = anyChanged || status == QStringLiteral("library_changed");
    anyCribChanged = anyCribChanged || status == QStringLiteral("crib_changed");
  }
  m_update->setEnabled(anyChanged);
  m_back->setEnabled(one && own);
  m_updateDesign->setEnabled(anyCribChanged);
}

QString CamToolLibraryDialog::valueText(const QString& field, const QJsonValue& value) const {
  if (value.isNull() || value.isUndefined()) {
    return QStringLiteral("—");
  }
  const auto length = [this](double mm) { return m_host.lengthText ? m_host.lengthText(mm) : plain(mm); };
  if (field == QStringLiteral("diameter") || field == QStringLiteral("shank_diameter") ||
      field == QStringLiteral("flute_length") || field == QStringLiteral("length")) {
    return length(value.toDouble());
  }
  if (field == QStringLiteral("flutes")) {
    return QString::number(value.toInt());
  }
  if (field == QStringLiteral("tool_material")) {
    return materialText(value.toString());
  }
  if (field == QStringLiteral("shape")) {
    const QJsonObject shape = value.toObject();
    QStringList parts;
    for (auto it = shape.constBegin(); it != shape.constEnd(); ++it) {
      if (it.key() == QStringLiteral("kind")) {
        continue;
      }
      const QString name = QString(it.key()).replace(QLatin1Char('_'), QLatin1Char(' '));
      if (it.value().isDouble()) {
        const bool lengthKey = it.key().contains(QStringLiteral("diameter")) || it.key().contains(QStringLiteral("radius")) ||
                               it.key().contains(QStringLiteral("length")) || it.key() == QStringLiteral("pitch");
        parts << QStringLiteral("%1 %2").arg(name, lengthKey ? length(it.value().toDouble()) : plain(it.value().toDouble()));
      } else if (it.value().isBool()) {
        if (it.value().toBool()) {
          parts << name;
        }
      } else if (it.value().isString()) {
        parts << QStringLiteral("%1 %2").arg(name, it.value().toString());
      }
    }
    const QString kind = shapeName(text(shape, "kind"));
    return parts.isEmpty() ? kind : QStringLiteral("%1 (%2)").arg(kind, parts.join(QStringLiteral(", ")));
  }
  if (field == QStringLiteral("neck")) {
    const QJsonObject neck = value.toObject();
    return tr("Ø %1 × %2").arg(length(numberOf(neck, "diameter")), length(numberOf(neck, "length")));
  }
  if (field == QStringLiteral("cutting")) {
    const QJsonObject cutting = value.toObject();
    return unitsJoined(tr("%1 rpm, feed %2, plunge %3"), "1")
        .arg(plain(numberOf(cutting, "spindle_rpm")), feedInUnit(numberOf(cutting, "feed"), m_host.lengthUnit),
             feedInUnit(numberOf(cutting, "plunge_feed"), m_host.lengthUnit));
  }
  if (field == QStringLiteral("insert")) {
    const QJsonObject insert = value.toObject();
    QStringList parts;
    for (const char* key : {"insert", "holder"}) {
      if (!text(insert, key).isEmpty()) {
        parts << text(insert, key);
      }
    }
    parts << tr("tip %1°, approach %2°")
                 .arg(plain(numberOf(insert, "tip_angle")), plain(numberOf(insert, "approach_angle")));
    return parts.join(QStringLiteral(", "));
  }
  if (field == QStringLiteral("catalog")) {
    const QJsonObject catalog = value.toObject();
    QStringList parts;
    for (const char* key : {"vendor", "part_number", "notes"}) {
      if (!text(catalog, key).isEmpty()) {
        parts << text(catalog, key);
      }
    }
    return parts.join(QStringLiteral(", "));
  }
  if (value.isString()) {
    return value.toString();
  }
  if (value.isDouble()) {
    return plain(value.toDouble());
  }
  const QJsonDocument document = value.isObject() ? QJsonDocument(value.toObject()) : QJsonDocument(value.toArray());
  return QString::fromUtf8(document.toJson(QJsonDocument::Compact));
}

// ---------------------------------------------------------------------------
// Commands

bool CamToolLibraryDialog::run(const QJsonObject& command, const QString& what, QJsonObject* result) {
  QJsonObject out;
  const QString cmd = command.value(QStringLiteral("cmd")).toString();
  if (m_host.run(command, &out)) {
    if (result != nullptr) {
      *result = out;
    }
    return true;
  }
  const QString reason = m_host.lastError();
  qInfo().noquote() << QStringLiteral("CAM tool library: %1 refused: %2").arg(cmd, reason);
  sheetWarning(this, windowTitle(), QStringLiteral("%1:\n%2").arg(what, modelMessage(userText(reason))));
  return false;
}

void CamToolLibraryDialog::tell(const QString& said) {
  m_status->setText(said);
  qInfo().noquote() << QStringLiteral("CAM tool library: %1").arg(said);
}

void CamToolLibraryDialog::newLibrary() {
  QString library = QStringLiteral("user");
  if (!m_host.projectFolder.isEmpty()) {
    const QStringList places = {libraryLabel(QStringLiteral("user")), libraryLabel(QStringLiteral("project"))};
    bool ok = false;
    const QString chosen = QInputDialog::getItem(this, tr("New Library"), tr("Where the library is kept:"), places, 0,
                                                 false, &ok);
    if (!ok) {
      return;
    }
    library = chosen == places.at(1) ? QStringLiteral("project") : QStringLiteral("user");
  }
  bool ok = false;
  const QString name =
      QInputDialog::getText(this, tr("New Library"), tr("Name:"), QLineEdit::Normal, tr("Shop library"), &ok).trimmed();
  if (!ok || name.isEmpty()) {
    return;
  }
  const QString base = idFromName(name);
  QString id = base;
  for (int n = 2; !libraryJson(library, id).isEmpty(); ++n) {
    id = QStringLiteral("%1-%2").arg(base).arg(n);
  }
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_put")},
                   {QStringLiteral("id"), id},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("new"), true}},
                  library),
          tr("Could not make the library"))) {
    m_shown = {QStringLiteral("library"), library, id};
    refresh();
    tell(tr("Made the standard library %1.").arg(name));
  }
}

void CamToolLibraryDialog::renameLibrary() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  if (entry.isEmpty()) {
    return;
  }
  bool ok = false;
  const QString name = QInputDialog::getText(this, tr("Rename Library"), tr("Name:"), QLineEdit::Normal,
                                             text(entry, "name"), &ok)
                           .trimmed();
  if (!ok || name.isEmpty() || name == text(entry, "name")) {
    return;
  }
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_put")},
                   {QStringLiteral("id"), m_shown.id},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("expected_version"), entry.value(QStringLiteral("version"))}},
                  m_shown.library),
          tr("Could not rename the library"))) {
    refresh();
    tell(tr("Renamed the library %1.").arg(name));
  }
}

void CamToolLibraryDialog::deleteLibrary() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  if (entry.isEmpty()) {
    return;
  }
  const int count = static_cast<int>(entry.value(QStringLiteral("tools")).toArray().size());
  if (sheetQuestion(this, tr("Delete Library"),
                    tr("Delete the standard library %1 and its %n tool(s)? Tool cribs that took tools from it keep "
                       "them, marked “Library tool gone”.",
                       nullptr, count)
                        .arg(text(entry, "name"))) != QMessageBox::Yes) {
    return;
  }
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_delete")}, {QStringLiteral("id"), m_shown.id}},
                  m_shown.library),
          tr("Could not delete the library"))) {
    const QString name = text(entry, "name");
    m_shown = {};
    m_tree->setCurrentItem(nullptr);
    refresh();
    tell(tr("Deleted the standard library %1.").arg(name));
  }
}

QList<std::pair<QString, QJsonObject>> CamToolLibraryDialog::calculatorMachines() const {
  QList<std::pair<QString, QJsonObject>> machines;
  const auto add = [&machines](const QString& label, const QJsonObject& body) {
    if (!body.isEmpty() && !isLathe(body)) {
      machines.append({label, body});
    }
  };
  if (m_shown.kind == QStringLiteral("crib")) {
    const QJsonObject body = m_cribMachine.value(QStringLiteral("machine")).toObject();
    add(text(body, "name"), body);
    return machines;
  }
  for (const QJsonValue& value : m_designMachines) {
    const QJsonObject machine = value.toObject();
    if (m_shown.kind != QStringLiteral("design") || text(machine, "id") == m_shown.id) {
      const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
      add(tr("%1 (this design)").arg(text(body, "name")), body);
    }
  }
  if (m_shown.kind == QStringLiteral("design")) {
    return machines;
  }
  for (const QJsonValue& value : m_cribs) {
    const QJsonObject crib = value.toObject();
    try {
      const QJsonObject read = ask(inPlace({{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                                            {QStringLiteral("id"), text(crib, "id")}},
                                           text(crib, "library")),
                                   false);
      const QJsonObject body = read.value(QStringLiteral("machine")).toObject().value(QStringLiteral("machine")).toObject();
      add(text(body, "name"), body);
    } catch (const std::exception&) {
      // A crib that cannot be read is left out of the list.
    }
  }
  return machines;
}

void CamToolLibraryDialog::newTool() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  if (entry.isEmpty()) {
    return;
  }
  CamToolEditorOptions options;
  options.title = tr("New Tool");
  options.library = true;
  options.query = m_host.query;
  options.lengthUnit = m_host.lengthUnit;
  options.machines = calculatorMachines();
  const std::optional<QJsonObject> tool = editCamTool(this, QJsonObject(), options);
  if (!tool) {
    return;
  }
  QJsonObject result;
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_tool_put")},
                   {QStringLiteral("file"), m_shown.id},
                   {QStringLiteral("tool"), *tool},
                   {QStringLiteral("expected_version"), entry.value(QStringLiteral("version"))}},
                  m_shown.library),
          tr("Could not add the tool"), &result)) {
    const QJsonObject kept = result.value(QStringLiteral("tool")).toObject();
    m_selectIds = {text(kept, "id")};
    refresh();
    tell(tr("Added %1 to %2.").arg(text(kept.value(QStringLiteral("tool")).toObject(), "name"), text(entry, "name")));
  }
}

void CamToolLibraryDialog::editTool() {
  const int index = currentRow();
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  if (index < 0 || entry.isEmpty()) {
    return;
  }
  const QJsonObject row = m_rows.at(index).toObject();
  const QJsonObject stored = row.value(QStringLiteral("tool")).toObject();
  CamToolEditorOptions options;
  options.title = tr("Edit Tool");
  options.library = true;
  options.query = m_host.query;
  options.lengthUnit = m_host.lengthUnit;
  options.machines = calculatorMachines();
  const std::optional<QJsonObject> tool = editCamTool(this, stored, options);
  if (!tool) {
    return;
  }
  QJsonObject result;
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_tool_put")},
                   {QStringLiteral("file"), m_shown.id},
                   {QStringLiteral("tool_id"), text(row, "id")},
                   {QStringLiteral("tool"), *tool},
                   {QStringLiteral("expected_version"), entry.value(QStringLiteral("version"))}},
                  m_shown.library),
          tr("Could not change the tool"), &result)) {
    const QJsonObject kept = result.value(QStringLiteral("tool")).toObject();
    m_selectIds = {text(kept, "id")};
    refresh();
    tell(kept.value(QStringLiteral("version")).toInt() > row.value(QStringLiteral("version")).toInt()
             ? tr("Changed %1: now version %2. Cribs that have it show “Library changed”.")
                   .arg(text(kept.value(QStringLiteral("tool")).toObject(), "name"))
                   .arg(kept.value(QStringLiteral("version")).toInt())
             : tr("Nothing changed."));
  }
}

void CamToolLibraryDialog::duplicateTools() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  const QList<int> rows = selectedRows();
  if (entry.isEmpty() || rows.isEmpty()) {
    return;
  }
  int version = entry.value(QStringLiteral("version")).toInt();
  QStringList ids;
  for (int index : rows) {
    QJsonObject tool = asInput(m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject());
    tool.insert(QStringLiteral("name"), tr("%1 (copy)").arg(text(tool, "name")));
    QJsonObject result;
    if (!run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_tool_put")},
                      {QStringLiteral("file"), m_shown.id},
                      {QStringLiteral("tool"), tool},
                      {QStringLiteral("expected_version"), version}},
                     m_shown.library),
             tr("Could not duplicate the tool"), &result)) {
      break;
    }
    version = result.value(QStringLiteral("version")).toInt();
    ids << text(result.value(QStringLiteral("tool")).toObject(), "id");
  }
  m_selectIds = ids;
  refresh();
  if (!ids.isEmpty()) {
    tell(tr("Duplicated %n tool(s).", nullptr, static_cast<int>(ids.size())));
  }
}

void CamToolLibraryDialog::deleteTools() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  const QList<int> rows = selectedRows();
  if (entry.isEmpty() || rows.isEmpty()) {
    return;
  }
  QStringList names;
  for (int index : rows) {
    names << text(m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject(), "name");
  }
  if (sheetQuestion(this, tr("Delete Tool"),
                    tr("Delete these tools from %1? Tool cribs that took them keep them, marked “Library tool "
                       "gone”.\n\n%2")
                        .arg(text(entry, "name"), listed(names))) != QMessageBox::Yes) {
    return;
  }
  int version = entry.value(QStringLiteral("version")).toInt();
  int done = 0;
  for (int index : rows) {
    QJsonObject result;
    if (!run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_tool_delete")},
                      {QStringLiteral("file"), m_shown.id},
                      {QStringLiteral("tool_id"), text(m_rows.at(index).toObject(), "id")},
                      {QStringLiteral("expected_version"), version}},
                     m_shown.library),
             tr("Could not delete the tool"), &result)) {
      break;
    }
    version = result.value(QStringLiteral("version")).toInt();
    ++done;
  }
  refresh();
  if (done > 0) {
    tell(tr("Deleted %n tool(s) from the library.", nullptr, done));
  }
}

void CamToolLibraryDialog::fillAddMenu() {
  m_addMenu->clear();
  for (const QJsonValue& value : m_cribs) {
    const QJsonObject entry = value.toObject();
    const QString library = text(entry, "library");
    const QString id = text(entry, "id");
    QString label = text(entry, "name").isEmpty() ? id : text(entry, "name");
    if (library == QStringLiteral("project")) {
      label = QStringLiteral("%1  (%2)").arg(label, tr("this project"));
    }
    m_addMenu->addAction(label, this, [this, library, id] { addToCrib(library, id, selectedRows()); });
  }
}

void CamToolLibraryDialog::addToCrib(const QString& library, const QString& machine, const QList<int>& rows) {
  if (m_shown.kind != QStringLiteral("library") || rows.isEmpty()) {
    return;
  }
  const QString name = cribName(library, machine);
  std::optional<int> number;
  if (rows.size() == 1) {
    // The next free number offered; another typed is refused when taken.
    const QJsonObject read = ask(inPlace({{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                                          {QStringLiteral("id"), machine}},
                                         library),
                                 false);
    QSet<int> taken;
    for (const QJsonValue& value : toolsOf(read.value(QStringLiteral("machine")).toObject())) {
      taken.insert(value.toObject().value(QStringLiteral("number")).toInt());
    }
    int next = 1;
    while (taken.contains(next)) {
      ++next;
    }
    // A lathe's numbers are its turret stations.
    const QJsonObject body =
        read.value(QStringLiteral("machine")).toObject().value(QStringLiteral("machine")).toObject();
    const int top = isLathe(body) ? std::clamp(body.value(QStringLiteral("lathe"))
                                                   .toObject()
                                                   .value(QStringLiteral("turret_stations"))
                                                   .toInt(99),
                                               1, 99)
                                  : 999;
    bool ok = false;
    const int chosen = QInputDialog::getInt(this, tr("Add to Crib"), tr("Tool number in %1:").arg(name),
                                            std::min(next, top), 1, top, 1, &ok);
    if (!ok) {
      return;
    }
    number = chosen;
  }
  QStringList added;
  QList<int> numbers;
  for (int index : rows) {
    const QJsonObject row = m_rows.at(index).toObject();
    QJsonObject command = inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_crib_add")},
                                   {QStringLiteral("machine"), machine},
                                   {QStringLiteral("from"), QJsonObject{{QStringLiteral("library"), m_shown.library},
                                                                        {QStringLiteral("file"), m_shown.id},
                                                                        {QStringLiteral("tool"), text(row, "id")}}}},
                                  library);
    if (number) {
      command.insert(QStringLiteral("number"), *number);
    }
    QJsonObject result;
    if (!run(command, tr("Could not add the tool to %1").arg(name), &result)) {
      break;
    }
    const int at = result.value(QStringLiteral("number")).toInt();
    numbers << at;
    added << toolLabel(at, text(row.value(QStringLiteral("tool")).toObject(), "name"));
  }
  if (!added.isEmpty()) {
    refresh();
    tell(tr("Added to %1: %2.").arg(name, added.join(QStringLiteral(", "))));
  }
}

// ---------------------------------------------------------------------------
// Tools into a machine of This Design (drag onto it, Copy and Paste).

QJsonArray CamToolLibraryDialog::toolsForDesign(const QList<int>& rows) const {
  QJsonArray items;
  const bool library = m_shown.kind == QStringLiteral("library");
  for (int index : rows) {
    const QJsonObject row = m_rows.at(index).toObject();
    QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
    if (tool.isEmpty()) {
      continue;
    }
    if (library) {
      // A library tool has no number; it keeps where it came from.
      tool.insert(QStringLiteral("number"), 0);
      tool.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("library"), m_shown.library},
                                                        {QStringLiteral("file"), m_shown.id},
                                                        {QStringLiteral("tool"), text(row, "id")},
                                                        {QStringLiteral("version"), row.value(QStringLiteral("version"))}});
    }
    items.append(QJsonObject{{QStringLiteral("tool"), tool}, {QStringLiteral("numbered"), !library}});
  }
  return items;
}

void CamToolLibraryDialog::addToDesign(const QString& machineId, const QJsonArray& items) {
  QJsonObject machine;
  for (const QJsonValue& value : m_designMachines) {
    if (text(value.toObject(), "id") == machineId) {
      machine = value.toObject();
    }
  }
  if (machine.isEmpty() || items.isEmpty()) {
    return;
  }
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  const QString name = text(body, "name").isEmpty() ? machineId : text(body, "name");
  const bool lathe = isLathe(body);
  QMap<int, QJsonObject> byNumber;
  for (const QJsonValue& value : toolsOf(machine)) {
    byNumber.insert(value.toObject().value(QStringLiteral("number")).toInt(), value.toObject());
  }
  // The operations that cut with each tool now (Replace says them).
  QHash<int, QStringList> usedBy;
  const QJsonObject changes = ask({{QStringLiteral("query"), QStringLiteral("cam_design_tool_changes")},
                                   {QStringLiteral("machine"), machineId}},
                                  true);
  for (const QJsonValue& value : changes.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject entry = value.toObject();
    for (const QJsonValue& op : entry.value(QStringLiteral("used_by")).toArray()) {
      usedBy[entry.value(QStringLiteral("number")).toInt()] << text(op.toObject(), "name");
    }
  }
  const auto nextFree = [&byNumber] {
    int n = 1;
    while (byNumber.contains(n)) {
      ++n;
    }
    return n;
  };
  QStringList added;
  QStringList skipped;
  QList<int> numbers;
  bool regenerates = false;
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    QJsonObject tool = item.value(QStringLiteral("tool")).toObject();
    const QString toolName = text(tool, "name");
    const bool latheTool = latheKinds().contains(text(tool.value(QStringLiteral("shape")).toObject(), "kind"));
    if (latheTool && !lathe) {
      skipped << tr("%1: a lathe tool, and %2 is a milling machine").arg(toolName, name);
      continue;
    }
    int number = tool.value(QStringLiteral("number")).toInt();
    if (!item.value(QStringLiteral("numbered")).toBool() || number < 1) {
      if (items.size() == 1) {
        bool ok = false;
        number = QInputDialog::getInt(this, tr("Add to Design"), tr("Tool number in this design's %1:").arg(name),
                                      nextFree(), 1, 999, 1, &ok);
        if (!ok) {
          return;
        }
      } else {
        number = nextFree();
      }
    }
    if (byNumber.contains(number)) {
      // Taken: replace it, or the next free number.
      const QString there = toolLabel(number, text(byNumber.value(number), "name"));
      const QStringList cut = usedBy.value(number);
      QString said = tr("%1 in this design's %2 has that number.").arg(there, name);
      if (!cut.isEmpty()) {
        said += QStringLiteral(" ") +
                tr("Replacing it regenerates the operations that cut with it: %1.").arg(cut.join(QStringLiteral(", ")));
      }
      QMessageBox box(QMessageBox::Question, tr("Add to Design"),
                      said + QStringLiteral("\n\n") + tr("Replace it with %1, or give %1 T%2?").arg(toolName).arg(nextFree()),
                      QMessageBox::NoButton, this);
      QAbstractButton* replaceButton = box.addButton(tr("Replace T%1").arg(number), QMessageBox::DestructiveRole);
      QPushButton* nextButton = box.addButton(tr("Use T%1").arg(nextFree()), QMessageBox::AcceptRole);
      box.addButton(QMessageBox::Cancel);
      box.setDefaultButton(nextButton);
      box.exec();
      if (box.clickedButton() == replaceButton) {
        regenerates = regenerates || !cut.isEmpty();
      } else if (box.clickedButton() == nextButton) {
        number = nextFree();
      } else {
        skipped << tr("%1: left out").arg(toolName);
        continue;
      }
    }
    tool.insert(QStringLiteral("number"), number);
    byNumber.insert(number, tool);
    numbers << number;
    added << toolLabel(number, toolName);
  }
  if (added.isEmpty()) {
    if (!skipped.isEmpty()) {
      tell(tr("Nothing added to %1: %2.").arg(name, skipped.join(QStringLiteral("; "))));
    }
    return;
  }
  QJsonArray tools;
  for (const QJsonObject& tool : std::as_const(byNumber)) {
    tools.append(tool);
  }
  QJsonObject toolList = machine.value(QStringLiteral("tools")).toObject();
  toolList.insert(QStringLiteral("tools"), tools);
  machine.insert(QStringLiteral("tools"), toolList);
  if (!run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), machine}},
           tr("Could not add the tools to the design"))) {
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM tool library: added to design %1: %2").arg(machineId, added.join(QStringLiteral(", ")));
  if (m_shown.kind == QStringLiteral("design") && m_shown.id == machineId) {
    m_select = numbers;
  }
  refresh();
  QString said = regenerates ? tr("Added to this design's %1: %2; the operations that cut with the replaced tools "
                                  "regenerate.")
                                   .arg(name, added.join(QStringLiteral(", ")))
                             : tr("Added to this design's %1: %2.").arg(name, added.join(QStringLiteral(", ")));
  if (!skipped.isEmpty()) {
    said += QStringLiteral(" ") + tr("Not added: %1.").arg(skipped.join(QStringLiteral("; ")));
  }
  tell(said);
}

void CamToolLibraryDialog::copyTools() {
  const QJsonArray items = toolsForDesign(selectedRows());
  if (items.isEmpty()) {
    return;
  }
  // A crib's or a design machine's tools also as Machines and Tools copies
  // them (the clipboard, with their numbers): pasted into any crib or
  // design machine.
  if (CamMachinesDialog* table = machineTable()) {
    table->copyGiven();
  } else if (QApplication::clipboard()->mimeData() != nullptr &&
             QApplication::clipboard()->mimeData()->hasFormat(toolsMime())) {
    QApplication::clipboard()->clear();
  }
  m_copied = items;
  qInfo().noquote() << QStringLiteral("CAM tool library: copied %1 tool(s) from %2 %3")
                           .arg(items.size())
                           .arg(m_shown.kind, m_shown.id);
  tell(tr("Copied %n tool(s): choose a machine under This Design and Paste (Ctrl+V).", nullptr,
          static_cast<int>(items.size())));
}

void CamToolLibraryDialog::pasteTools() {
  // Tools a crib or design machine copied: into the crib or design machine
  // shown, as Machines and Tools pastes them.
  const QMimeData* clip = QApplication::clipboard()->mimeData();
  if (clip != nullptr && clip->hasFormat(toolsMime())) {
    if (CamMachinesDialog* table = machineTable()) {
      table->pasteGiven();
      return;
    }
  }
  if (m_copied.isEmpty()) {
    tell(tr("Copy tools first (Ctrl+C), then Paste them into a machine under This Design."));
    return;
  }
  if (m_shown.kind != QStringLiteral("design")) {
    tell(tr("Paste puts tools into a machine under This Design; choose one first. A crib takes library tools by Add "
            "to Crib."));
    return;
  }
  addToDesign(m_shown.id, m_copied);
}

void CamToolLibraryDialog::tableMenu(const QPoint& at) {
  QMenu menu(this);
  const QList<int> rows = selectedRows();
  QAction* copy = menu.addAction(tr("Copy"), this, &CamToolLibraryDialog::copyTools);
  copy->setShortcut(QKeySequence::Copy);
  copy->setEnabled(!rows.isEmpty());
  QAction* paste = menu.addAction(tr("Paste"), this, &CamToolLibraryDialog::pasteTools);
  paste->setShortcut(QKeySequence::Paste);
  paste->setEnabled(!m_copied.isEmpty() && m_shown.kind == QStringLiteral("design"));
  if (m_host.design && !m_designMachines.isEmpty()) {
    QMenu* into = menu.addMenu(tr("Add to Design"));
    into->setEnabled(!rows.isEmpty());
    for (const QJsonValue& value : m_designMachines) {
      const QJsonObject machine = value.toObject();
      const QString id = text(machine, "id");
      if (m_shown.kind == QStringLiteral("design") && id == m_shown.id) {
        continue;
      }
      const QString name = text(machine.value(QStringLiteral("machine")).toObject(), "name");
      into->addAction(name.isEmpty() ? id : name, this, [this, id, rows] { addToDesign(id, toolsForDesign(rows)); });
    }
    into->setEnabled(!rows.isEmpty() && !into->isEmpty());
  }
  if (m_shown.kind == QStringLiteral("crib") || m_shown.kind == QStringLiteral("design")) {
    menu.addSeparator();
    QMenu* more = menu.addMenu(tr("Tools"));
    more->setObjectName(QStringLiteral("camToolLibraryMachineToolsSub"));
    fillMachineToolsMenu(more);
  }
  execMenu(&menu, m_table->viewport()->mapToGlobal(at));
}

// This Design's tool (its own copy, not the crib's): edited as Machines and
// Tools… edits it, `cam_tool_put` on the design's machine, one undo step.
void CamToolLibraryDialog::editDesignTool() {
  const int index = currentRow();
  if (index < 0 || m_shown.kind != QStringLiteral("design")) {
    return;
  }
  QJsonObject machine;
  for (const QJsonValue& value : m_designMachines) {
    if (text(value.toObject(), "id") == m_shown.id) {
      machine = value.toObject();
    }
  }
  const int number =
      m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject().value(QStringLiteral("number")).toInt();
  QJsonObject tool;
  QList<int> taken;
  for (const QJsonValue& value : toolsOf(machine)) {
    const int other = value.toObject().value(QStringLiteral("number")).toInt();
    if (other == number) {
      tool = value.toObject();
    } else {
      taken << other;
    }
  }
  if (tool.isEmpty()) {
    return;
  }
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  CamToolEditorOptions options;
  options.title = tr("Edit Tool (this design)");
  options.numbered = true;
  options.number = number;
  options.taken = taken;
  options.lathe = isLathe(body);
  options.mills = latheMills(body);
  options.query = m_host.query;
  options.lengthUnit = m_host.lengthUnit;
  options.machines = calculatorMachines();
  const std::optional<QJsonObject> changed = editCamTool(this, tool, options);
  if (!changed) {
    return;
  }
  if (changed->value(QStringLiteral("number")).toInt() != number) {
    tell(tr("A tool's number is changed in Machines and Tools…, where the operations follow it."));
    return;
  }
  QJsonObject result;
  if (run({{QStringLiteral("cmd"), QStringLiteral("cam_tool_put")}, {QStringLiteral("machine"), m_shown.id},
           {QStringLiteral("tool"), *changed}},
          tr("Could not change the tool"), &result)) {
    refresh();
    tell(tr("Changed T%1 in this design only; the crib is as it was.").arg(number));
  }
}

void CamToolLibraryDialog::editCribTool() {
  const int index = currentRow();
  if (index < 0 || m_shown.kind != QStringLiteral("crib")) {
    return;
  }
  const QJsonObject tool = m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject();
  const int number = tool.value(QStringLiteral("number")).toInt();
  QList<int> taken;
  for (const QJsonValue& value : toolsOf(m_cribMachine)) {
    const int other = value.toObject().value(QStringLiteral("number")).toInt();
    if (other != number) {
      taken << other;
    }
  }
  const QJsonObject body = m_cribMachine.value(QStringLiteral("machine")).toObject();
  std::optional<QJsonObject> changed;
  {
    CamToolEditorOptions options;
    options.title = tr("Edit Tool");
    options.numbered = true;
    options.number = number;
    options.taken = taken;
    options.lathe = m_cribLathe;
    options.mills = latheMills(body);
    options.query = m_host.query;
    options.lengthUnit = m_host.lengthUnit;
    options.machines = calculatorMachines();
    for (const QJsonValue& field : tool.value(QStringLiteral("own")).toArray()) {
      options.own << field.toString();
    }
    // Its library tool, for Library Value.
    const QJsonObject source = tool.value(QStringLiteral("source")).toObject();
    for (const QJsonValue& value :
         libraryJson(text(source, "library"), text(source, "file")).value(QStringLiteral("tools")).toArray()) {
      if (text(value.toObject(), "id") == text(source, "tool")) {
        options.libraryTool = value.toObject().value(QStringLiteral("tool")).toObject();
      }
    }
    changed = editCamTool(this, tool, options);
  }
  if (!changed) {
    return;
  }
  const int newNumber = changed->value(QStringLiteral("number")).toInt();
  if (newNumber == number) {
    if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_library_tool_put")},
                     {QStringLiteral("machine"), m_shown.id},
                     {QStringLiteral("tool"), *changed}},
                    m_shown.library),
            tr("Could not change the tool"))) {
      m_select = {number};
      refresh();
      tell(tr("Changed %1. The values you changed are now its own.").arg(toolLabel(number, text(*changed, "name"))));
    }
    return;
  }
  // Another number: the tool as the model keeps it, its library link and
  // own values carried along, the machine written whole (a library has no
  // operations to follow it).
  QJsonObject resolved;
  try {
    resolved = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_tool_shape")}, {QStringLiteral("tool"), *changed}})
                   .toObject()
                   .value(QStringLiteral("tool"))
                   .toObject();
  } catch (const std::exception& e) {
    const QString reason = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM tool library: renumber refused: %1").arg(reason);
    sheetWarning(this, windowTitle(), QStringLiteral("%1:\n%2").arg(tr("Could not change the tool"), modelMessage(userText(reason))));
    return;
  }
  for (const char* key : {"source", "own"}) {
    if (tool.contains(QLatin1String(key))) {
      resolved.insert(QLatin1String(key), tool.value(QLatin1String(key)));
    }
  }
  QJsonArray tools;
  for (const QJsonValue& value : toolsOf(m_cribMachine)) {
    tools.append(value.toObject().value(QStringLiteral("number")).toInt() == number ? QJsonValue(resolved) : value);
  }
  QJsonObject machine = putForm(m_cribMachine);
  machine.remove(QStringLiteral("origin"));
  QJsonObject toolsJson = machine.value(QStringLiteral("tools")).toObject();
  toolsJson.insert(QStringLiteral("tools"), tools);
  machine.insert(QStringLiteral("tools"), toolsJson);
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_library_put")}, {QStringLiteral("machine"), machine}},
                  m_shown.library),
          tr("Could not change the tool's number"))) {
    m_select = {newNumber};
    refresh();
    tell(tr("%1 is now T%2.").arg(toolLabel(number, text(resolved, "name"))).arg(newNumber));
  }
}

void CamToolLibraryDialog::updateFromLibrary() {
  // The selected tools whose library changed; none selected among them:
  // every one.
  QList<UpdateEntry> entries;
  const auto collect = [&](bool selectedOnly) {
    const QList<int> chosen = selectedRows();
    for (int i = 0; i < m_rows.size(); ++i) {
      if (selectedOnly && !chosen.contains(i)) {
        continue;
      }
      const QJsonObject row = m_rows.at(i).toObject();
      const QJsonObject change = row.value(QStringLiteral("change")).toObject();
      if (text(change, "status") != QStringLiteral("library_changed")) {
        continue;
      }
      const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
      const QJsonObject source = tool.value(QStringLiteral("source")).toObject();
      UpdateEntry entry;
      entry.number = tool.value(QStringLiteral("number")).toInt();
      entry.title = tr("%1, from %2 version %3")
                        .arg(toolLabel(entry.number, text(tool, "name")),
                             libraryName(text(source, "library"), text(source, "file")))
                        .arg(change.value(QStringLiteral("library_version")).toInt());
      entry.changes = change.value(QStringLiteral("changes")).toArray();
      entries << entry;
    }
  };
  collect(true);
  if (entries.isEmpty()) {
    collect(false);
  }
  if (entries.isEmpty()) {
    tell(tr("Every tool of this crib is up to date with its library."));
    return;
  }
  const QList<int> numbers =
      askUpdate(tr("Update from Library"),
                tr("These tools' library tools changed. Ticked tools take the library's values; the values a tool "
                   "keeps as its own stay. Designs change only when you update them from the crib."),
                tr("In the crib now"), tr("After the update"), entries, tr("Update"));
  if (numbers.isEmpty()) {
    return;
  }
  QJsonArray asked;
  for (int n : numbers) {
    asked.append(n);
  }
  QJsonObject result;
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_crib_update")},
                   {QStringLiteral("machine"), m_shown.id},
                   {QStringLiteral("numbers"), asked},
                   {QStringLiteral("expected_version"), m_cribVersion}},
                  m_shown.library),
          tr("Could not update the crib"), &result)) {
    m_select = numbers;
    refresh();
    QStringList updated;
    for (const QJsonValue& n : result.value(QStringLiteral("updated")).toArray()) {
      updated << QStringLiteral("T%1").arg(n.toInt());
    }
    tell(tr("Updated from the library: %1.").arg(updated.join(QStringLiteral(", "))));
  }
}

void CamToolLibraryDialog::fillBackMenu() {
  m_backMenu->clear();
  const int index = currentRow();
  if (index < 0) {
    return;
  }
  const QJsonObject row = m_rows.at(index).toObject();
  const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
  QHash<QString, QJsonValue> libraryValues;
  for (const QJsonValue& value : row.value(QStringLiteral("change")).toObject().value(QStringLiteral("changes")).toArray()) {
    libraryValues.insert(text(value.toObject(), "field"), value.toObject().value(QStringLiteral("then")));
  }
  for (const QJsonValue& value : tool.value(QStringLiteral("own")).toArray()) {
    const QString field = value.toString();
    const QString label = libraryValues.contains(field)
                              ? tr("%1: %2 → %3")
                                    .arg(fieldLabel(field), valueText(field, tool.value(field)),
                                         valueText(field, libraryValues.value(field)))
                              : fieldLabel(field);
    m_backMenu->addAction(label, this, [this, field] { backToLibrary(field); });
  }
}

void CamToolLibraryDialog::backToLibrary(const QString& field) {
  const int index = currentRow();
  if (index < 0) {
    return;
  }
  const QJsonObject tool = m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject();
  const int number = tool.value(QStringLiteral("number")).toInt();
  if (run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_crib_back_to_library")},
                   {QStringLiteral("machine"), m_shown.id},
                   {QStringLiteral("number"), number},
                   {QStringLiteral("field"), field},
                   {QStringLiteral("expected_version"), m_cribVersion}},
                  m_shown.library),
          tr("Could not give the value back to the library"))) {
    m_select = {number};
    refresh();
    tell(tr("%1 takes its library tool's %2 again.").arg(toolLabel(number, text(tool, "name")), fieldLabel(field).toLower()));
  }
}

void CamToolLibraryDialog::removeFromCrib() {
  const QList<int> rows = selectedRows();
  if (rows.isEmpty()) {
    return;
  }
  QStringList names;
  for (int index : rows) {
    const QJsonObject tool = m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject();
    names << toolLabel(tool.value(QStringLiteral("number")).toInt(), text(tool, "name"));
  }
  if (sheetQuestion(this, tr("Remove from Crib"),
                    tr("Take these tools out of %1? Designs that copied the machine keep their copies.\n\n%2")
                        .arg(cribName(m_shown.library, m_shown.id), listed(names))) != QMessageBox::Yes) {
    return;
  }
  int done = 0;
  for (int index : rows) {
    const int number = m_rows.at(index).toObject().value(QStringLiteral("tool")).toObject().value(QStringLiteral("number")).toInt();
    if (!run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_library_tool_delete")},
                      {QStringLiteral("machine"), m_shown.id},
                      {QStringLiteral("number"), number}},
                     m_shown.library),
             tr("Could not remove the tool"))) {
      break;
    }
    ++done;
  }
  refresh();
  if (done > 0) {
    tell(tr("Removed %n tool(s) from the crib.", nullptr, done));
  }
}

void CamToolLibraryDialog::updateDesign() {
  QList<UpdateEntry> entries;
  const auto collect = [&](bool selectedOnly) {
    const QList<int> chosen = selectedRows();
    for (int i = 0; i < m_rows.size(); ++i) {
      if (selectedOnly && !chosen.contains(i)) {
        continue;
      }
      const QJsonObject row = m_rows.at(i).toObject();
      const QJsonObject change = row.value(QStringLiteral("change")).toObject();
      if (text(change, "status") != QStringLiteral("crib_changed")) {
        continue;
      }
      const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
      UpdateEntry entry;
      entry.number = tool.value(QStringLiteral("number")).toInt();
      entry.title = toolLabel(entry.number, text(tool, "name"));
      entry.changes = change.value(QStringLiteral("changes")).toArray();
      for (const QJsonValue& value : change.value(QStringLiteral("used_by")).toArray()) {
        entry.usedBy << text(value.toObject(), "name");
      }
      entries << entry;
    }
  };
  collect(true);
  if (entries.isEmpty()) {
    collect(false);
  }
  if (entries.isEmpty()) {
    tell(tr("Every tool of the design is the same as in its crib."));
    return;
  }
  const QList<int> numbers =
      askUpdate(tr("Update from Crib"),
                tr("These tools differ from the crib the machine came from. Ticked tools take the crib's values "
                   "(one undo step); the operations that cut with them regenerate, and their programs change."),
                tr("In the design now"), tr("In the crib"), entries, tr("Update Design"));
  if (numbers.isEmpty()) {
    return;
  }
  QJsonArray asked;
  for (int n : numbers) {
    asked.append(n);
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_design_tool_update")},
                      {QStringLiteral("machine"), m_shown.id},
                      {QStringLiteral("numbers"), asked}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  bool regenerates = false;
  for (const UpdateEntry& entry : entries) {
    regenerates = regenerates || (numbers.contains(entry.number) && !entry.usedBy.isEmpty());
  }
  QJsonObject result;
  if (run(command, tr("Could not update the design's tools"), &result)) {
    m_select = numbers;
    refresh();
    QStringList updated;
    for (const QJsonValue& n : result.value(QStringLiteral("updated")).toArray()) {
      updated << QStringLiteral("T%1").arg(n.toInt());
    }
    tell(regenerates ? tr("Updated the design's %1 from the crib; the operations that cut with them regenerate.")
                           .arg(updated.join(QStringLiteral(", ")))
                     : tr("Updated the design's %1 from the crib.").arg(updated.join(QStringLiteral(", "))));
  }
}

QList<int> CamToolLibraryDialog::askUpdate(const QString& title, const QString& intro, const QString& nowLabel,
                                           const QString& thenLabel, const QList<UpdateEntry>& entries,
                                           const QString& accept) {
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camToolLibraryUpdateDialog"));
  dialog.setWindowTitle(title);
  dialog.resize(760, 460);
  auto* layout = new QVBoxLayout(&dialog);
  auto* introLabel = new QLabel(intro);
  introLabel->setWordWrap(true);
  layout->addWidget(introLabel);
  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("camToolLibraryUpdateTree"));
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  tree->setHeaderLabels({tr("Value"), nowLabel, thenLabel});
  tree->setColumnWidth(0, 240);
  tree->setColumnWidth(1, 220);
  QList<QTreeWidgetItem*> tops;
  for (const UpdateEntry& entry : entries) {
    auto* top = new QTreeWidgetItem(tree, {entry.title});
    top->setFlags(top->flags() | Qt::ItemIsUserCheckable);
    top->setCheckState(0, Qt::Checked);
    top->setData(0, Qt::UserRole, entry.number);
    QFont bold = top->font(0);
    bold.setBold(true);
    top->setFont(0, bold);
    for (const QJsonValue& value : entry.changes) {
      const QJsonObject change = value.toObject();
      const QString field = text(change, "field");
      const bool own = change.value(QStringLiteral("own")).toBool();
      // Other Values: a row per value that differs ("insert approach
      // angle: 60 -> 95"), not the two objects whole.
      if (field == QStringLiteral("other")) {
        QList<std::tuple<QString, QJsonValue, QJsonValue>> leaves;
        std::function<void(const QString&, const QJsonValue&, const QJsonValue&)> walk =
            [&](const QString& path, const QJsonValue& now, const QJsonValue& then) {
              if (now == then) {
                return;
              }
              if (now.isObject() && then.isObject()) {
                QStringList keys = now.toObject().keys() + then.toObject().keys();
                keys.removeDuplicates();
                keys.sort();
                for (const QString& key : keys) {
                  walk(path.isEmpty() ? key : path + QLatin1Char(' ') + key, now.toObject().value(key),
                       then.toObject().value(key));
                }
                return;
              }
              leaves.append({path, now, then});
            };
        walk(QString(), change.value(QStringLiteral("now")), change.value(QStringLiteral("then")));
        const auto shown = [](const QJsonValue& v) {
          if (v.isUndefined() || v.isNull()) {
            return tr("none");
          }
          if (v.isDouble()) {
            return QString::number(v.toDouble(), 'g', 10);
          }
          if (v.isBool()) {
            return v.toBool() ? tr("yes") : tr("no");
          }
          if (v.isString()) {
            return v.toString();
          }
          return QString::fromUtf8(QJsonDocument::fromVariant(v.toVariant()).toJson(QJsonDocument::Compact));
        };
        for (const auto& [path, now, then] : leaves) {
          QString label = path;
          label.replace(QLatin1Char('_'), QLatin1Char(' '));
          if (!label.isEmpty()) {
            label[0] = label.at(0).toUpper();
          }
          auto* leaf = new QTreeWidgetItem(top, {label, shown(now), shown(then)});
          for (int column = 0; column < 3; ++column) {
            leaf->setToolTip(column, leaf->text(column));
          }
        }
        continue;
      }
      auto* row = new QTreeWidgetItem(
          top, {fieldLabel(field), valueText(field, change.value(QStringLiteral("now"))),
                own ? tr("kept: its own value (the library has %1)").arg(valueText(field, change.value(QStringLiteral("then"))))
                    : valueText(field, change.value(QStringLiteral("then")))});
      if (own) {
        for (int column = 0; column < 3; ++column) {
          row->setForeground(column, tree->palette().color(QPalette::PlaceholderText));
        }
      }
      for (int column = 0; column < 3; ++column) {
        row->setToolTip(column, row->text(column));
      }
    }
    if (!entry.usedBy.isEmpty()) {
      new QTreeWidgetItem(top, {tr("Regenerates"), entry.usedBy.join(QStringLiteral(", "))});
    }
    tops << top;
  }
  for (QTreeWidgetItem* top : tops) {
    top->setFirstColumnSpanned(true);
  }
  tree->expandAll();
  layout->addWidget(tree, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(accept);
  ok->setObjectName(QStringLiteral("camToolLibraryUpdateAccept"));
  ok->setDefault(true);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(tree, &QTreeWidget::itemChanged, &dialog, [tops, ok] {
    ok->setEnabled(std::any_of(tops.begin(), tops.end(), [](const QTreeWidgetItem* t) { return t->checkState(0) == Qt::Checked; }));
  });
  qInfo().noquote() << QStringLiteral("CAM tool library: %1 shows %2 tool(s)").arg(title).arg(entries.size());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return {};
  }
  QList<int> numbers;
  for (const QTreeWidgetItem* top : tops) {
    if (top->checkState(0) == Qt::Checked) {
      numbers << top->data(0, Qt::UserRole).toInt();
    }
  }
  return numbers;
}

// ---------------------------------------------------------------------------
// Library tools dragged onto a crib in the tree, any tools onto a machine
// of This Design.

bool CamToolLibraryDialog::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_tree->viewport() &&
      (event->type() == QEvent::DragEnter || event->type() == QEvent::DragMove || event->type() == QEvent::Drop)) {
    auto* drag = static_cast<QDropEvent*>(event);
    const QTreeWidgetItem* over = m_tree->itemAt(drag->position().toPoint());
    const bool onCrib = drag->source() == m_table && m_shown.kind == QStringLiteral("library") && over != nullptr &&
                        over->data(0, kNodeKind).toString() == QStringLiteral("crib");
    // A crib's or design machine's tools onto another crib (copied, moved
    // with Shift), or moved with Shift onto a design machine (ML2).
    const bool fromMachine = m_shown.kind == QStringLiteral("crib") || m_shown.kind == QStringLiteral("design");
    const bool shift = (drag->modifiers() & Qt::ShiftModifier) != 0;
    const QString overKind = over != nullptr ? over->data(0, kNodeKind).toString() : QString();
    const bool overShown = over != nullptr && overKind == m_shown.kind &&
                           over->data(0, kNodeId).toString() == m_shown.id &&
                           over->data(0, kNodeLibrary).toString() == m_shown.library;
    const bool transfer = drag->source() == m_table && fromMachine && !overShown &&
                          (overKind == QStringLiteral("crib") || (overKind == QStringLiteral("design") && shift));
    if (transfer && event->type() != QEvent::DragEnter) {
      drag->setDropAction(shift ? Qt::MoveAction : Qt::CopyAction);
      drag->accept();
      if (event->type() == QEvent::Drop) {
        const QString library = overKind == QStringLiteral("design") ? QString() : over->data(0, kNodeLibrary).toString();
        const QString machine = over->data(0, kNodeId).toString();
        const QList<int> numbers = selectedNumbers();
        QMetaObject::invokeMethod(
            this,
            [this, library, machine, numbers, shift] {
              if (CamMachinesDialog* table = machineTable()) {
                table->actFor(m_shown.id, numbers);
                qInfo().noquote() << QStringLiteral("CAM tool library: %1 %2 tool(s) to %3 %4")
                                         .arg(shift ? QStringLiteral("move") : QStringLiteral("copy"))
                                         .arg(numbers.size())
                                         .arg(library.isEmpty() ? QStringLiteral("design") : library, machine);
                table->transferTo(library, machine, shift);
              }
            },
            Qt::QueuedConnection);
      }
      return true;
    }
    // Any tools onto a machine of This Design (not the one shown).
    const bool onDesign = drag->source() == m_table && over != nullptr &&
                          over->data(0, kNodeKind).toString() == QStringLiteral("design") &&
                          !(m_shown.kind == QStringLiteral("design") && over->data(0, kNodeId).toString() == m_shown.id);
    if (event->type() == QEvent::DragEnter) {
      // Entered anywhere over the tree: moves over it decide.
      if (drag->source() == m_table) {
        drag->acceptProposedAction();
      } else {
        drag->ignore();
      }
      return true;
    }
    if (!onCrib && !onDesign) {
      drag->ignore();
      return true;
    }
    drag->acceptProposedAction();
    if (event->type() == QEvent::Drop && onDesign) {
      const QString machine = over->data(0, kNodeId).toString();
      const QJsonArray items = toolsForDesign(selectedRows());
      afterEventWhenReadable(this, [this, machine, items] { addToDesign(machine, items); });
      return true;
    }
    if (event->type() == QEvent::Drop) {
      const QString library = over->data(0, kNodeLibrary).toString();
      const QString machine = over->data(0, kNodeId).toString();
      const QList<int> rows = selectedRows();
      // After the drop has finished: the number is asked in a dialog.
      afterEventWhenReadable(this, [this, library, machine, rows] { addToCrib(library, machine, rows); });
    }
    return true;
  }
  return QDialog::eventFilter(watched, event);
}

// Getting started

void CamToolLibraryDialog::buildFromCribs() {
  // Your library's cribs (the machines of Machine Library…).
  const QString library = QStringLiteral("user");
  const QJsonArray groups =
      ask(inPlace({{QStringLiteral("query"), QStringLiteral("cam_crib_groups")}}, library), false)
          .value(QStringLiteral("groups"))
          .toArray();
  qInfo().noquote() << QStringLiteral("CAM tool library: crib groups %1").arg(groups.size());
  if (groups.isEmpty()) {
    sheetInformation(this, tr("Build from Cribs"),
                     tr("Every tool of your machines comes from a standard library already, or they have "
                        "none."));
    return;
  }
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camFromCribsDialog"));
  dialog.setWindowTitle(tr("Build from Cribs"));
  dialog.resize(760, 520);
  auto* layout = new QVBoxLayout(&dialog);
  auto* said = new QLabel(tr("The same tool in several machines becomes one library tool. Each machine's tool keeps "
                             "its values: where it differs from the library tool (stick-out, holder, speeds…) the "
                             "value stays its own. Nothing cuts or posts differently."));
  said->setWordWrap(true);
  layout->addWidget(said);
  auto* list = new QTreeWidget;
  list->setObjectName(QStringLiteral("camFromCribsGroups"));
  panel::setCompactIndentation(list, panel::Indent::GroupedList);
  list->setColumnCount(2);
  list->setHeaderLabels({tr("Library Tool"), tr("Machines' Tools")});
  list->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  int members = 0;
  for (const QJsonValue& value : groups) {
    const QJsonObject group = value.toObject();
    const QJsonObject tool = group.value(QStringLiteral("tool")).toObject();
    QStringList where;
    auto* row = new QTreeWidgetItem(list);
    for (const QJsonValue& m : group.value(QStringLiteral("members")).toArray()) {
      const QJsonObject member = m.toObject();
      const QString label = QStringLiteral("%1 T%2").arg(text(member, "machine_name"))
                                .arg(member.value(QStringLiteral("number")).toInt());
      where << label;
      QStringList own;
      for (const QJsonValue& f : member.value(QStringLiteral("own")).toArray()) {
        own << fieldLabel(f.toString());
      }
      auto* child = new QTreeWidgetItem(row, {QStringLiteral("%1 T%2 %3")
                                                  .arg(text(member, "machine_name"))
                                                  .arg(member.value(QStringLiteral("number")).toInt())
                                                  .arg(text(member, "name")),
                                              own.isEmpty() ? tr("as the library tool")
                                                            : tr("keeps its own: %1").arg(own.join(QStringLiteral(", ")))});
      child->setFlags(Qt::ItemIsEnabled);
      ++members;
    }
    row->setText(0, text(tool, "name").isEmpty() ? shapeName(text(tool.value(QStringLiteral("shape")).toObject(), "kind"))
                                                 : text(tool, "name"));
    row->setText(1, where.join(QStringLiteral(", ")));
    row->setFlags(Qt::ItemIsEnabled | Qt::ItemIsUserCheckable | Qt::ItemIsSelectable);
    row->setCheckState(0, Qt::Checked);
  }
  layout->addWidget(list, 1);
  auto* form = new QFormLayout;
  auto* target = new QComboBox;
  target->setObjectName(QStringLiteral("camFromCribsTarget"));
  target->addItem(tr("A new library"), QString());
  for (const QJsonValue& value : m_libraries) {
    const QJsonObject entry = value.toObject();
    if (text(entry, "library") == library) {
      target->addItem(text(entry, "name"), text(entry, "id"));
    }
  }
  auto* name = new QLineEdit(tr("Shop library"));
  name->setObjectName(QStringLiteral("camFromCribsName"));
  form->addRow(tr("Into"), target);
  form->addRow(tr("New Library's Name"), name);
  layout->addLayout(form);
  QObject::connect(target, &QComboBox::currentIndexChanged, &dialog,
                   [target, name] { name->setEnabled(target->currentData().toString().isEmpty()); });
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setText(tr("Build"));
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  qInfo().noquote() << QStringLiteral("CAM tool library: build from cribs asked: %1 group(s), %2 tool(s)")
                           .arg(groups.size())
                           .arg(members);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QJsonArray chosen;
  for (int i = 0; i < list->topLevelItemCount(); ++i) {
    if (list->topLevelItem(i)->checkState(0) != Qt::Checked) {
      continue;
    }
    QJsonArray refs;
    for (const QJsonValue& m : groups.at(i).toObject().value(QStringLiteral("members")).toArray()) {
      refs.append(QJsonObject{{QStringLiteral("machine"), m.toObject().value(QStringLiteral("machine"))},
                              {QStringLiteral("number"), m.toObject().value(QStringLiteral("number"))}});
    }
    chosen.append(refs);
  }
  if (chosen.isEmpty()) {
    return;
  }
  QString id = target->currentData().toString();
  const bool made = id.isEmpty();
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_from_cribs")},
                      {QStringLiteral("groups"), chosen}};
  if (made) {
    const QString newName = name->text().trimmed().isEmpty() ? tr("Shop library") : name->text().trimmed();
    const QString base = idFromName(newName);
    id = base;
    for (int n = 2; !libraryJson(library, id).isEmpty(); ++n) {
      id = QStringLiteral("%1-%2").arg(base).arg(n);
    }
    command.insert(QStringLiteral("name"), newName);
    command.insert(QStringLiteral("new"), true);
  } else {
    command.insert(QStringLiteral("expected_version"), libraryJson(library, id).value(QStringLiteral("version")));
  }
  command.insert(QStringLiteral("file"), id);
  QJsonObject result;
  if (run(inPlace(command, library), tr("Could not build the library"), &result)) {
    m_shown = {QStringLiteral("library"), library, id};
    refresh();
    // Two counts: two texts of their own, joined (docs/ui-conventions.md,
    // Counts).
    tell(tr("%1 and %2; nothing cuts differently.")
             .arg(tr("Made %n library tool(s) from your machines' tools", nullptr,
                     static_cast<int>(result.value(QStringLiteral("tools")).toArray().size())),
                  tr("linked %n machine tool(s) to them", nullptr, result.value(QStringLiteral("linked")).toInt())));
  }
}

void CamToolLibraryDialog::importTools() {
  const QJsonObject entry = libraryJson(m_shown.library, m_shown.id);
  if (m_shown.kind != QStringLiteral("library") || entry.isEmpty()) {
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
    tell(tr("Could not read %1: %2").arg(QFileInfo(path).fileName(), modelMessage(userText(reason))));
    return;
  }
  const auto reasons = [&read](const QString& key) {
    QStringList lines;
    for (const QJsonValue& value : read.value(key).toArray()) {
      const QJsonObject left = value.toObject();
      lines << QStringLiteral("• %1: %2")
                   .arg(text(left, "name").isEmpty() ? tr("A tool without a name") : text(left, "name"),
                        modelMessage(userText(text(left, "reason"))));
    }
    return lines;
  };
  const QStringList skipped = reasons(QStringLiteral("skipped"));
  const QStringList toCheck = reasons(QStringLiteral("to_check"));
  QJsonArray tools;
  for (const QJsonValue& value : read.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject tool = value.toObject();
    QJsonObject input = asInput(tool);
    input.remove(QStringLiteral("mount"));
    input.remove(QStringLiteral("offset"));
    tools.append(input);
  }
  qInfo().noquote() << QStringLiteral("CAM tool library: import read %1: %2 tool(s), %3 skipped")
                           .arg(logname::file(QFileInfo(path).fileName()))
                           .arg(tools.size())
                           .arg(skipped.size());
  const QString notRead = skipped.isEmpty() ? QString()
                                            : QStringLiteral("\n\n") +
                                                  tr("Not read (%n):", nullptr, static_cast<int>(skipped.size())) +
                                                  QStringLiteral("\n") + listed(skipped);
  if (tools.isEmpty()) {
    sheetInformation(this, tr("Import Tools"), tr("The file has no tool.") + notRead);
    return;
  }
  const QString check = toCheck.isEmpty() ? QString()
                                          : QStringLiteral("\n\n") +
                                                tr("To check (%n):", nullptr, static_cast<int>(toCheck.size())) +
                                                QStringLiteral("\n") + listed(toCheck);
  if (sheetQuestion(this, tr("Import Tools"),
                    tr("Add %n tool(s) of %1 to %2?", nullptr, static_cast<int>(tools.size()))
                            .arg(QFileInfo(path).fileName(), text(entry, "name")) +
                        check + notRead,
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::Yes) != QMessageBox::Yes) {
    return;
  }
  int version = entry.value(QStringLiteral("version")).toInt();
  QStringList ids;
  for (const QJsonValue& tool : std::as_const(tools)) {
    QJsonObject result;
    if (!run(inPlace({{QStringLiteral("cmd"), QStringLiteral("cam_tool_library_tool_put")},
                      {QStringLiteral("file"), m_shown.id},
                      {QStringLiteral("tool"), tool},
                      {QStringLiteral("expected_version"), version}},
                     m_shown.library),
             tr("Could not import %1").arg(text(tool.toObject(), "name")), &result)) {
      break;
    }
    version = result.value(QStringLiteral("version")).toInt();
    ids << text(result.value(QStringLiteral("tool")).toObject(), "id");
  }
  m_selectIds = ids;
  refresh();
  tell(tr("Imported %n tool(s) from %1 into %2.", nullptr, static_cast<int>(ids.size()))
           .arg(QFileInfo(path).fileName(), text(entry, "name")));
}

QList<int> CamToolLibraryDialog::selectedNumbers() const {
  QList<int> numbers;
  for (int row : selectedRows()) {
    numbers << m_rows.at(row).toObject().value(QStringLiteral("tool")).toObject().value(QStringLiteral("number")).toInt();
  }
  return numbers;
}

CamMachinesDialog* CamToolLibraryDialog::machineTable() {
  const bool design = m_shown.kind == QStringLiteral("design");
  if (!design && m_shown.kind != QStringLiteral("crib")) {
    return nullptr;
  }
  CamMachinesDialog*& table = design ? m_designTable : m_cribTable;
  if (table == nullptr) {
    CamMachinesDialog::Host host = m_host;
    host.library = design ? QString() : m_shown.library;
    table = new CamMachinesDialog(host, this);
    table->embedInLibraries();
    table->hide();
    // Its messages carry this window's title.
    table->setWindowTitle(window()->windowTitle());
    // What the table changed shows here at once.
    connect(table, &CamMachinesDialog::toolsChanged, this, [this] { refresh(); });
  } else if (!design) {
    table->showLibrary(m_shown.library);
  }
  table->actFor(m_shown.id, selectedNumbers());
  return table;
}

void CamToolLibraryDialog::fillMachineToolsMenu(QMenu* menu) {
  menu->clear();
  if (CamMachinesDialog* table = machineTable()) {
    table->fillToolsMenu(menu);
  }
}

void CamToolLibraryDialog::showCrib(const QString& library, const QString& machine) {
  m_shown = {QStringLiteral("crib"), library, machine};
  refresh();
}

void CamToolLibraryDialog::reject() {
  if (m_embedded) {
    if (auto* outer = qobject_cast<QDialog*>(window()); outer != nullptr && outer != this) {
      outer->reject();
    }
    return;
  }
  QDialog::reject();
}

void CamToolLibraryDialog::embedInLibraries() {
  setWindowFlags(Qt::Widget);
  m_embedded = true;
  for (QDialogButtonBox* box : findChildren<QDialogButtonBox*>(Qt::FindDirectChildrenOnly)) {
    box->hide();
  }
}

void CamToolLibraryDialog::showDesignMachine(const QString& machine, bool update) {
  m_shown = {QStringLiteral("design"), QString(), machine};
  refresh();
  if (update) {
    QTimer::singleShot(0, this, [this] {
      if (m_updateDesign->isEnabled()) {
        updateDesign();
      } else {
        tell(tr("The design's tools are as the crib has them."));
      }
    });
  }
}

} // namespace mitcad
