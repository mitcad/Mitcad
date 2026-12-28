// SPDX-License-Identifier: MIT
#include "SymbolLibraryDialog.hpp"

#include <algorithm>
#include <utility>

#include <QDebug>
#include <QDialogButtonBox>
#include <QDir>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QSet>
#include <QSignalBlocker>
#include <QStandardPaths>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"
#include "SymbolPicture.hpp"
#include "SymbolTexts.hpp"

namespace mitcad::symbols {

namespace {

constexpr int kSymbolRole = Qt::UserRole + 1;
constexpr int kLibraryRole = Qt::UserRole + 2;
constexpr int kPicture = 24;
const QString kDesign = QStringLiteral("design");
const QString kMy = QStringLiteral("my");
const QString kMitcad = QStringLiteral("mitcad");
const QString kSuffix = QStringLiteral(".mitcad-symbols");

QString documents() {
  const QString folder = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  return folder.isEmpty() ? QDir::homePath() : folder;
}

QString fileFilter() {
  return QObject::tr("MitCad symbol library (*%1)").arg(kSuffix) + QStringLiteral(";;") + QObject::tr("All files (*)");
}

// The name, group and search words of a symbol; of several only the group,
// which they are all given.
class SymbolForm : public QDialog {
public:
  SymbolForm(const QList<QJsonObject>& symbols, QWidget* parent) : QDialog(parent) {
    setObjectName(QStringLiteral("symbolEdit"));
    setWindowTitle(QObject::tr("Edit Symbol"));
    const QJsonObject first = symbols.constFirst();
    auto* column = new QVBoxLayout(this);
    auto* form = new QFormLayout;
    form->setFieldGrowthPolicy(QFormLayout::ExpandingFieldsGrow);
    column->addLayout(form);
    if (symbols.size() == 1) {
      m_name = field(QStringLiteral("symbolEditName"), first.value(QStringLiteral("name")).toString(),
                     QObject::tr("The symbol's name in its library"));
      form->addRow(QObject::tr("Name"), m_name);
    }
    m_group = field(QStringLiteral("symbolEditGroup"), first.value(QStringLiteral("group")).toString(),
                    QObject::tr("Its group in the library; / makes a subgroup"));
    form->addRow(QObject::tr("Group"), m_group);
    if (symbols.size() == 1) {
      m_words = field(QStringLiteral("symbolEditWords"), first.value(QStringLiteral("words")).toString(),
                      QObject::tr("Other words the symbol is found by"));
      form->addRow(QObject::tr("Search Words"), m_words);
    }
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    column->addWidget(buttons);
    setMinimumWidth(uiRoomSize(360));
  }

  // The fields as `symbol.edit` takes them.
  QJsonObject values() const {
    QJsonObject out{{QStringLiteral("group"), m_group->text().trimmed()}};
    if (m_name != nullptr) {
      out.insert(QStringLiteral("name"), m_name->text().trimmed());
    }
    if (m_words != nullptr) {
      out.insert(QStringLiteral("words"), m_words->text().trimmed());
    }
    return out;
  }

private:
  QLineEdit* field(const QString& name, const QString& text, const QString& tip) {
    auto* made = new QLineEdit(text, this);
    made->setObjectName(name);
    made->setToolTip(tip);
    return made;
  }

  QLineEdit* m_name = nullptr;
  QLineEdit* m_group = nullptr;
  QLineEdit* m_words = nullptr;
};

} // namespace

QStringList SymbolLibraryDialog::Chosen::ids() const {
  QStringList out;
  for (const QJsonObject& symbol : symbols) {
    out << symbol.value(QStringLiteral("id")).toString();
  }
  return out;
}

SymbolLibraryDialog::SymbolLibraryDialog(SymbolQuery query, Run run, QWidget* parent)
    : QDialog(parent), m_query(std::move(query)), m_run(std::move(run)) {
  setObjectName(QStringLiteral("symbolLibrary"));
  setWindowTitle(tr("Symbol Library"));
  auto* column = new QVBoxLayout(this);
  m_filter = new QLineEdit(this);
  m_filter->setObjectName(QStringLiteral("symbolLibraryFilter"));
  m_filter->setPlaceholderText(tr("Search Symbols"));
  m_filter->setClearButtonEnabled(true);
  m_filter->setToolTip(tr("Finds symbols by name, group and search words"));
  column->addWidget(m_filter);
  m_tree = new QTreeWidget(this);
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setObjectName(QStringLiteral("symbolLibraryTree"));
  m_tree->setHeaderLabels({tr("Name"), tr("Size"), tr("Search Words")});
  m_tree->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_tree->setIconSize(uiIconSize(kPicture, kPicture));
  m_tree->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  column->addWidget(m_tree, 1);
  m_problems = new QLabel(this);
  m_problems->setObjectName(QStringLiteral("symbolLibraryProblems"));
  m_problems->setWordWrap(true);
  m_problems->hide();
  column->addWidget(m_problems);

  const auto button = [this](const QString& text, const char* name, const QString& tip) {
    auto* made = new QPushButton(text, this);
    made->setObjectName(QString::fromLatin1(name));
    made->setToolTip(tip);
    made->setAutoDefault(false);
    return made;
  };
  m_edit = button(tr("Edit…"), "symbolLibraryEdit", tr("Changes the name, the group and the search words"));
  m_delete = button(tr("Delete"), "symbolLibraryDelete",
                    tr("Deletes the selected symbols from their library; those placed stay"));
  m_toDesign = button(tr("Copy to This Design"), "symbolLibraryToDesign",
                      tr("Copies the selected symbols into the design's own library"));
  m_toMy = button(tr("Copy to My Library"), "symbolLibraryToMy",
                  tr("Copies the selected symbols into this computer's library for every design"));
  m_export = button(tr("Export Library…"), "symbolLibraryExport",
                    tr("Writes the library of the selection as one file"));
  m_import = button(tr("Import Library…"), "symbolLibraryImport",
                    tr("Reads a library file into the library of the selection"));
  connect(m_edit, &QPushButton::clicked, this, &SymbolLibraryDialog::edit);
  connect(m_delete, &QPushButton::clicked, this, &SymbolLibraryDialog::remove);
  connect(m_toDesign, &QPushButton::clicked, this, [this] { copyTo(kDesign); });
  connect(m_toMy, &QPushButton::clicked, this, [this] { copyTo(kMy); });
  connect(m_export, &QPushButton::clicked, this, &SymbolLibraryDialog::exportLibrary);
  connect(m_import, &QPushButton::clicked, this, &SymbolLibraryDialog::importLibrary);
  auto* edits = new QHBoxLayout;
  for (QPushButton* each : {m_edit, m_delete, m_toDesign, m_toMy}) {
    edits->addWidget(each);
  }
  edits->addStretch(1);
  column->addLayout(edits);
  auto* files = new QHBoxLayout;
  files->addWidget(m_export);
  files->addWidget(m_import);
  files->addStretch(1);
  column->addLayout(files);
  auto* close = new QDialogButtonBox(QDialogButtonBox::Close, this);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  column->addWidget(close);

  connect(m_filter, &QLineEdit::textChanged, this, &SymbolLibraryDialog::applyFilter);
  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, &SymbolLibraryDialog::updateButtons);
  connect(m_tree, &QTreeWidget::itemDoubleClicked, this, [this](const QTreeWidgetItem* item) {
    if (item->data(0, kSymbolRole).isValid() && m_edit->isEnabled()) {
      edit();
    }
  });
  resize(uiRoomSize(640), uiRoomSize(560));
  refresh();
}

void SymbolLibraryDialog::refresh() {
  QSet<QString> selected;
  for (const QTreeWidgetItem* item : m_tree->selectedItems()) {
    if (item->data(0, kSymbolRole).isValid()) {
      selected.insert(symbolKey(item->data(0, kSymbolRole).toJsonObject()));
    }
  }
  const QString library = selectedLibrary();
  const QJsonObject answer = findSymbols(m_query, QString());
  QStringList logged;
  QStringList problems;
  {
    const QSignalBlocker quiet(m_tree);
    m_tree->clear();
    // By library, then by group and name.
    QList<QJsonObject> symbols;
    for (const QJsonValue& value : answer.value(QStringLiteral("symbols")).toArray()) {
      symbols << value.toObject();
    }
    const auto order = [](const QJsonObject& symbol) {
      return shownSymbolGroup(symbol.value(QStringLiteral("group")).toString()).toLower() + QLatin1Char('\n') +
             shownSymbolText(symbol.value(QStringLiteral("name")).toString()).toLower();
    };
    std::stable_sort(symbols.begin(), symbols.end(),
                     [&order](const QJsonObject& a, const QJsonObject& b) { return order(a) < order(b); });
    for (const QJsonValue& value : answer.value(QStringLiteral("libraries")).toArray()) {
      const QJsonObject each = value.toObject();
      const QString key = each.value(QStringLiteral("library")).toString();
      const QString title = symbolLibraryTitle(key);
      auto* top = new QTreeWidgetItem(m_tree, {title});
      top->setData(0, kLibraryRole, key);
      if (key == library) {
        m_tree->setCurrentItem(top, 0, QItemSelectionModel::NoUpdate);
        top->setSelected(selected.isEmpty());
      }
      for (const QJsonValue& problem : each.value(QStringLiteral("problems")).toArray()) {
        problems << problem.toString();
      }
      QHash<QString, QTreeWidgetItem*> groups;
      QStringList names;
      for (const QJsonObject& symbol : std::as_const(symbols)) {
        if (symbol.value(QStringLiteral("library")).toString() != key) {
          continue;
        }
        const QString group = symbol.value(QStringLiteral("group")).toString();
        QTreeWidgetItem* parent = top;
        QString path;
        for (const QString& level : group.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
          path += QLatin1Char('/') + level;
          QTreeWidgetItem*& item = groups[path];
          if (item == nullptr) {
            item = new QTreeWidgetItem(parent, {shownSymbolText(level)});
            item->setData(0, kLibraryRole, key);
          }
          parent = item;
        }
        const QString name = symbol.value(QStringLiteral("name")).toString();
        const bool paper = symbol.value(QStringLiteral("size")).toString() == QLatin1String("paper");
        auto* row = new QTreeWidgetItem(parent, {shownSymbolText(name), paper ? tr("Paper Size") : tr("True Size"),
                                                 symbol.value(QStringLiteral("words")).toString()});
        row->setData(0, kLibraryRole, key);
        row->setData(0, kSymbolRole, symbol);
        row->setIcon(0, symbolIcon(m_query({{QStringLiteral("query"), QStringLiteral("symbol_picture")},
                                            {QStringLiteral("symbol"), symbolKey(symbol)},
                                            {QStringLiteral("pixels"), kPicture}}),
                                   m_tree->iconSize(), m_tree));
        row->setSelected(selected.contains(symbolKey(symbol)));
        names << (group.isEmpty() ? name : group + QLatin1Char('/') + name);
      }
      top->setExpanded(key != kMitcad);
      // In English whatever the language: for the log.
      QString called = QStringLiteral("This Design");
      QString holds = names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
      if (key == kMy) {
        called = QStringLiteral("My Library");
      } else if (key == kMitcad) {
        called = QStringLiteral("MitCad");
        holds = QStringLiteral("%1 symbols").arg(names.size());
      }
      logged << called + QStringLiteral(": ") + holds;
    }
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      if ((*it)->parent() != nullptr && (*it)->childCount() > 0) {
        (*it)->setExpanded(true);
      }
    }
  }
  m_problems->setText(problems.join(QLatin1Char('\n')));
  m_problems->setVisible(!problems.isEmpty());
  applyFilter();
  updateButtons();
  qDebug().noquote() << QStringLiteral("Symbol Library: %1").arg(logged.join(QStringLiteral(" | ")));
}

void SymbolLibraryDialog::applyFilter() {
  const QString text = m_filter->text().trimmed();
  QSet<QString> found;
  if (!text.isEmpty()) {
    for (const QJsonValue& value : findSymbols(m_query, text).value(QStringLiteral("symbols")).toArray()) {
      found.insert(symbolKey(value.toObject()));
    }
  }
  // The rows found, with the groups and the library they are in.
  std::function<bool(QTreeWidgetItem*)> show = [&](QTreeWidgetItem* item) {
    const QVariant symbol = item->data(0, kSymbolRole);
    bool any = text.isEmpty() || (symbol.isValid() && found.contains(symbolKey(symbol.toJsonObject())));
    for (int i = 0; i < item->childCount(); ++i) {
      any = show(item->child(i)) || any;
    }
    item->setHidden(!any && item->parent() != nullptr);
    if (!text.isEmpty() && any) {
      item->setExpanded(true);
    }
    return any;
  };
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    show(m_tree->topLevelItem(i));
  }
}

SymbolLibraryDialog::Chosen SymbolLibraryDialog::chosen() const {
  Chosen out;
  for (const QTreeWidgetItem* item : m_tree->selectedItems()) {
    const QVariant symbol = item->data(0, kSymbolRole);
    if (!symbol.isValid() || item->isHidden()) {
      continue;
    }
    const QString library = item->data(0, kLibraryRole).toString();
    if (!out.library.isEmpty() && out.library != library) {
      return {};
    }
    out.library = library;
    out.symbols << symbol.toJsonObject();
  }
  return out;
}

QString SymbolLibraryDialog::selectedLibrary() const {
  const QList<QTreeWidgetItem*> items = m_tree->selectedItems();
  return items.isEmpty() ? kDesign : items.constFirst()->data(0, kLibraryRole).toString();
}

void SymbolLibraryDialog::updateButtons() {
  const Chosen picked = chosen();
  const bool any = !picked.symbols.isEmpty();
  const bool own = any && picked.library != kMitcad;
  m_edit->setEnabled(own);
  m_delete->setEnabled(own);
  m_toDesign->setEnabled(any && picked.library != kDesign);
  m_toMy->setEnabled(any && picked.library != kMy);
  m_import->setEnabled(selectedLibrary() != kMitcad);
}

bool SymbolLibraryDialog::change(const QString& what, const QJsonObject& command, QJsonObject* result) {
  const QString why = m_run(command, result);
  if (!why.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Symbol Library %1: refused: %2").arg(what, logname::text(why));
    sheetWarning(this, windowTitle(), why);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Symbol Library %1: done").arg(what);
  refresh();
  emit changed();
  return true;
}

void SymbolLibraryDialog::edit() {
  const Chosen picked = chosen();
  if (picked.symbols.isEmpty() || picked.library == kMitcad) {
    return;
  }
  SymbolForm form(picked.symbols, this);
  prepareModal(&form);
  if (execDialog(&form) != QDialog::Accepted) {
    return;
  }
  QJsonObject command = form.values();
  command.insert(QStringLiteral("cmd"), QStringLiteral("symbol.edit"));
  command.insert(QStringLiteral("library"), picked.library);
  command.insert(QStringLiteral("ids"), QJsonArray::fromStringList(picked.ids()));
  change(QStringLiteral("edit"), command);
}

void SymbolLibraryDialog::remove() {
  const Chosen picked = chosen();
  if (picked.symbols.isEmpty() || picked.library == kMitcad) {
    return;
  }
  // This Design's come back with Undo; My Library's do not.
  if (picked.library == kMy &&
      sheetQuestion(this, windowTitle(),
                    tr("Delete %n symbol(s) from My Library? This cannot be undone.", nullptr,
                       static_cast<int>(picked.symbols.size())),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
    return;
  }
  change(QStringLiteral("delete"), {{QStringLiteral("cmd"), QStringLiteral("symbol.delete")},
                                    {QStringLiteral("library"), picked.library},
                                    {QStringLiteral("ids"), QJsonArray::fromStringList(picked.ids())}});
}

QString SymbolLibraryDialog::askClash(const QString& library, const QStringList& names) {
  if (names.isEmpty()) {
    return QStringLiteral("skip"); // no name is there twice
  }
  QMessageBox box(QMessageBox::Question, windowTitle(),
                  names.size() == 1
                      ? tr("%1 has a symbol named %2 already.").arg(symbolLibraryTitle(library), names.constFirst())
                      : tr("%1 already has %n of these symbols.", nullptr, static_cast<int>(names.size()))
                            .arg(symbolLibraryTitle(library)),
                  QMessageBox::NoButton, this);
  box.setObjectName(QStringLiteral("symbolClash"));
  const QPushButton* replace = box.addButton(tr("Replace"), QMessageBox::AcceptRole);
  QPushButton* keep = box.addButton(tr("Keep Both"), QMessageBox::AcceptRole);
  const QPushButton* skip = box.addButton(tr("Skip"), QMessageBox::AcceptRole);
  box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(keep);
  prepareModal(&box);
  execDialog(&box);
  const QAbstractButton* clicked = box.clickedButton();
  if (clicked == replace) {
    return QStringLiteral("replace");
  }
  if (clicked == keep) {
    return QStringLiteral("keep_both");
  }
  return clicked == skip ? QStringLiteral("skip") : QString();
}

void SymbolLibraryDialog::copyTo(const QString& library) {
  const Chosen picked = chosen();
  if (picked.symbols.isEmpty() || picked.library == library) {
    return;
  }
  QSet<QString> there;
  for (const QJsonValue& value :
       findSymbols(m_query, QString(), library).value(QStringLiteral("symbols")).toArray()) {
    there.insert(value.toObject().value(QStringLiteral("name")).toString().toLower());
  }
  QStringList clashes;
  for (const QJsonObject& symbol : picked.symbols) {
    const QString name = symbol.value(QStringLiteral("name")).toString();
    if (there.contains(name.toLower())) {
      clashes << name;
    }
  }
  const QString clash = askClash(library, clashes);
  if (clash.isEmpty()) {
    return;
  }
  change(QStringLiteral("copy"), {{QStringLiteral("cmd"), QStringLiteral("symbol.copy")},
                                  {QStringLiteral("from"), picked.library},
                                  {QStringLiteral("ids"), QJsonArray::fromStringList(picked.ids())},
                                  {QStringLiteral("to"), library},
                                  {QStringLiteral("clash"), clash}});
}

void SymbolLibraryDialog::exportLibrary() {
  const QString library = selectedLibrary();
  QString path = dialogSaveFileName(this, tr("Export Library"),
                                    QDir(documents()).filePath(symbolLibraryTitle(library) + kSuffix), fileFilter());
  if (path.isEmpty()) {
    return;
  }
  if (!path.endsWith(kSuffix, Qt::CaseInsensitive)) {
    path += kSuffix;
  }
  change(QStringLiteral("export"), {{QStringLiteral("cmd"), QStringLiteral("symbol.export")},
                                    {QStringLiteral("library"), library},
                                    {QStringLiteral("path"), path}});
}

void SymbolLibraryDialog::importLibrary() {
  const QString library = selectedLibrary();
  const QString path = dialogOpenFileName(this, tr("Import Library"), documents(), fileFilter());
  if (path.isEmpty()) {
    return;
  }
  const QJsonObject plan = m_query({{QStringLiteral("query"), QStringLiteral("symbol_import")},
                                    {QStringLiteral("library"), library},
                                    {QStringLiteral("path"), path}});
  if (!plan.contains(QStringLiteral("count"))) {
    const QString why = plan.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
    qDebug().noquote() << QStringLiteral("Symbol Library import: refused: %1").arg(logname::text(why));
    sheetWarning(this, windowTitle(), why.isEmpty() ? tr("The library file could not be read.") : why);
    return;
  }
  QStringList names;
  for (const QJsonValue& name : plan.value(QStringLiteral("clashes")).toArray()) {
    names << name.toString();
  }
  const QString clash = askClash(library, names);
  if (clash.isEmpty()) {
    return;
  }
  change(QStringLiteral("import"), {{QStringLiteral("cmd"), QStringLiteral("symbol.import")},
                                    {QStringLiteral("library"), library},
                                    {QStringLiteral("path"), path},
                                    {QStringLiteral("clash"), clash}});
}

} // namespace mitcad::symbols
