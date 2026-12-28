// SPDX-License-Identifier: MIT
#include "MyPartNumbers.hpp"

#include <optional>

#include <QAbstractItemView>
#include <QDialogButtonBox>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSaveFile>
#include <QStandardPaths>
#include <QStringDecoder>
#include <QStringList>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../files/Libraries.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {
namespace {

constexpr int kSupplierRole = Qt::UserRole + 1;
// The largest file read; the model refuses a larger text too.
constexpr qint64 kLargestFile = 16 * 1024 * 1024;

QString textOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }
int countOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toInt(); }

// A library command's failure in words, empty for none.
QString failureOf(const QJsonObject& answer) {
  return modelMessage(textOf(answer.value(QStringLiteral("error")).toObject(), "message"));
}

// The headings of a saved bill of materials in the application's language
// (BuildLists.cpp's columns) and of the list, by the model's column keys.
QJsonObject shownHeadings() {
  const auto names = [](const QStringList& texts) { return QJsonArray::fromStringList(texts); };
  return {{QStringLiteral("designation"), names({MyPartNumbersBox::tr("Designation"), QObject::tr("Component")})},
          {QStringLiteral("supplier"), names({QObject::tr("Supplier")})},
          {QStringLiteral("part_number"), names({QObject::tr("Part Number")})},
          {QStringLiteral("material"), names({MyPartNumbersBox::tr("Material")})},
          {QStringLiteral("pack"), names({MyPartNumbersBox::tr("Pieces in Pack")})},
          {QStringLiteral("product_page"), names({MyPartNumbersBox::tr("Product Page")})}};
}

QTableWidgetItem* cell(const QString& text) {
  auto* item = new QTableWidgetItem(text);
  item->setFlags(Qt::ItemIsSelectable | Qt::ItemIsEnabled);
  return item;
}

QString startFolder(DialogGroup group) {
  return dialogStartFolder(group, QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation));
}

} // namespace

QList<OwnPartSupplier> ownPartSuppliers() {
  QList<OwnPartSupplier> out;
  const QJsonObject answer = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("my_part_numbers")}});
  if (const QString failure = failureOf(answer); !failure.isEmpty()) {
    qWarning().noquote() << QStringLiteral("My Part Numbers not read: %1").arg(logname::text(failure));
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("suppliers")).toArray()) {
    const QJsonObject supplier = value.toObject();
    out.append({textOf(supplier, "id"), textOf(supplier, "name"), countOf(supplier, "count")});
  }
  return out;
}

bool readTableText(const QByteArray& bytes, QString& text) {
  const auto decoded = [&bytes, &text](QStringConverter::Encoding encoding) {
    QStringDecoder decoder(encoding);
    const QString read = decoder.decode(bytes);
    if (decoder.hasError()) {
      return false;
    }
    text = read;
    return true;
  };
  if (const std::optional<QStringConverter::Encoding> marked = QStringConverter::encodingForData(bytes)) {
    return decoded(*marked);
  }
  return decoded(QStringConverter::Utf8) || decoded(QStringConverter::System);
}

PartNumberImportDialog::PartNumberImportDialog(const QJsonObject& check, QWidget* parent) : QDialog(parent) {
  setObjectName(QStringLiteral("partNumberImport"));
  setWindowTitle(tr("Import Part Numbers"));
  const int added = countOf(check, "new");
  const int changed = countOf(check, "changed");
  const int same = countOf(check, "same");
  const QJsonArray unmatched = check.value(QStringLiteral("unmatched")).toArray();
  auto* layout = new QVBoxLayout(this);
  auto* counts = new QLabel(
      tr("New: %1. Changed: %2. The same: %3. Not matched: %4.").arg(added).arg(changed).arg(same).arg(unmatched.size()));
  counts->setObjectName(QStringLiteral("partNumberImportCounts"));
  counts->setWordWrap(true);
  layout->addWidget(counts);
  if (added + changed == 0) {
    auto* none = new QLabel(tr("The file has nothing to add to My Part Numbers."));
    none->setWordWrap(true);
    layout->addWidget(none);
  }
  if (!unmatched.isEmpty()) {
    auto* label = new QLabel(tr("These rows are left out:"));
    layout->addWidget(label);
    auto* rows = new QTableWidget(static_cast<int>(unmatched.size()), 5);
    rows->setObjectName(QStringLiteral("partNumberImportUnmatched"));
    rows->setAccessibleName(tr("Rows left out"));
    rows->setHorizontalHeaderLabels(
        {tr("Line"), tr("Designation"), tr("Supplier"), tr("Part Number"), tr("Reason")});
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    rows->setWordWrap(false);
    mac::styleListTable(rows);
    for (int line = 0; line < rows->rowCount(); ++line) {
      const QJsonObject row = unmatched[line].toObject();
      const QString reason = modelMessage(textOf(row, "reason"));
      const QStringList texts{QString::number(countOf(row, "line")), textOf(row, "designation"),
                              textOf(row, "supplier"), textOf(row, "part_number"), reason};
      for (int c = 0; c < texts.size(); ++c) {
        rows->setItem(line, c, cell(texts[c]));
      }
      rows->item(line, 4)->setToolTip(reason);
      qInfo().noquote() << QStringLiteral("My Part Numbers row not matched: line %1, %2: %3")
                               .arg(texts[0], texts[1], logname::text(textOf(row, "reason")));
    }
    rows->horizontalHeader()->setDefaultAlignment(Qt::AlignLeft | Qt::AlignVCenter);
    rows->resizeColumnsToContents();
    rows->horizontalHeader()->setStretchLastSection(true);
    layout->addWidget(rows, 1);
    resize(860, 380);
  }
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  auto* accept = buttons->addButton(tr("&Import"), QDialogButtonBox::AcceptRole);
  accept->setObjectName(QStringLiteral("partNumberImportAccept"));
  accept->setToolTip(tr("Save the new and changed part numbers in My Part Numbers"));
  accept->setEnabled(added + changed > 0);
  accept->setDefault(added + changed > 0);
  mac::styleDialogButtons(buttons, accept);
  layout->addWidget(buttons);
  mac::styleDialog(this);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  qInfo().noquote() << QStringLiteral("My Part Numbers import read: %1 new, %2 changed, %3 the same, %4 not matched")
                           .arg(added)
                           .arg(changed)
                           .arg(same)
                           .arg(unmatched.size());
}

MyPartNumbersBox::MyPartNumbersBox(QWidget* parent) : QGroupBox(tr("My Part Numbers"), parent) {
  setObjectName(QStringLiteral("myPartNumbers"));
  auto* layout = new QVBoxLayout(this);
  auto* note = new QLabel(tr("Your own list of any supplier's part numbers for the sizes of library components. "
                             "The Supplier filters, Supplier Articles and the bill of materials use it in every "
                             "design. Import, Export and Remove act at once."));
  note->setWordWrap(true);
  layout->addWidget(note);
  m_suppliers = new QTableWidget(0, 2);
  m_suppliers->setObjectName(QStringLiteral("myPartNumbersSuppliers"));
  m_suppliers->setAccessibleName(tr("Suppliers of My Part Numbers"));
  m_suppliers->setToolTip(tr("The suppliers of your list and how many part numbers each has"));
  m_suppliers->setHorizontalHeaderLabels({tr("Supplier"), tr("Part Numbers")});
  m_suppliers->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_suppliers->setSelectionBehavior(QAbstractItemView::SelectRows);
  m_suppliers->setSelectionMode(QAbstractItemView::SingleSelection);
  m_suppliers->verticalHeader()->hide();
  m_suppliers->horizontalHeader()->setDefaultAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  m_suppliers->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  m_suppliers->setMinimumHeight(110);
  // Tab goes on to the buttons, not from cell to cell.
  m_suppliers->setTabKeyNavigation(false);
  mac::styleListTable(m_suppliers);
  layout->addWidget(m_suppliers, 1);
  auto* row = new QHBoxLayout;
  m_import = new QPushButton(tr("&Import…"));
  m_import->setObjectName(QStringLiteral("myPartNumbersImport"));
  m_import->setToolTip(tr("Read part numbers from a CSV file, after showing what would change"));
  m_export = new QPushButton(tr("&Export…"));
  m_export->setObjectName(QStringLiteral("myPartNumbersExport"));
  m_export->setToolTip(tr("Save the whole list as a CSV file that Import reads"));
  m_remove = new QPushButton(tr("Re&move"));
  m_remove->setObjectName(QStringLiteral("myPartNumbersRemove"));
  m_remove->setToolTip(tr("Remove the selected supplier's part numbers from your list"));
  for (QPushButton* button : {m_import, m_export, m_remove}) {
    // Return is Preferences' OK, not one of these.
    button->setAutoDefault(false);
    mac::auxiliaryButton(button);
    row->addWidget(button);
  }
  row->addStretch(1);
  layout->addLayout(row);
  connect(m_import, &QPushButton::clicked, this, &MyPartNumbersBox::importList);
  connect(m_export, &QPushButton::clicked, this, &MyPartNumbersBox::exportList);
  connect(m_remove, &QPushButton::clicked, this, &MyPartNumbersBox::removeSupplier);
  connect(m_suppliers, &QTableWidget::itemSelectionChanged, this, &MyPartNumbersBox::updateButtons);
  load();
}

void MyPartNumbersBox::load() {
  const QList<OwnPartSupplier> suppliers = ownPartSuppliers();
  m_suppliers->clearContents();
  m_suppliers->setRowCount(static_cast<int>(suppliers.size()));
  QStringList logged;
  for (int line = 0; line < suppliers.size(); ++line) {
    const OwnPartSupplier& supplier = suppliers[line];
    QTableWidgetItem* name = cell(supplier.name);
    name->setData(kSupplierRole, supplier.id);
    m_suppliers->setItem(line, 0, name);
    m_suppliers->setItem(line, 1, cell(QString::number(supplier.count)));
    logged << QStringLiteral("%1 %2").arg(supplier.name).arg(supplier.count);
  }
  m_suppliers->clearSelection();
  updateButtons();
  qInfo().noquote() << QStringLiteral("My Part Numbers: %1")
                           .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; ")));
}

void MyPartNumbersBox::updateButtons() {
  m_export->setEnabled(m_suppliers->rowCount() > 0);
  m_remove->setEnabled(m_suppliers->selectionModel()->hasSelection());
}

void MyPartNumbersBox::importList() {
  const QString title = tr("Import Part Numbers");
  const QString path = dialogOpenFileName(this, title, startFolder(DialogGroup::Import),
                                          tr("Lists (*.csv *.tsv *.txt);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  const auto refused = [this, &title](const QString& why) {
    qWarning().noquote() << QStringLiteral("My Part Numbers not imported: %1").arg(logname::text(why));
    sheetWarning(this, title, tr("Nothing was imported. %1").arg(why));
  };
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    refused(file.errorString());
    return;
  }
  if (file.size() > kLargestFile) {
    refused(tr("The file is too large for a list of part numbers"));
    return;
  }
  QString text;
  if (!readTableText(file.readAll(), text)) {
    refused(tr("The file is not a text file"));
    return;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("import_my_part_numbers")},
                            {QStringLiteral("text"), text},
                            {QStringLiteral("headings"), shownHeadings()}};
  // First what it would do; nothing is saved. Every size of the libraries is
  // looked through, which can take a moment.
  QJsonObject asked = command;
  asked.insert(QStringLiteral("check"), true);
  QGuiApplication::setOverrideCursor(Qt::WaitCursor);
  const QJsonObject check = libraryCommand(asked);
  QGuiApplication::restoreOverrideCursor();
  if (const QString failure = failureOf(check); !failure.isEmpty()) {
    refused(failure);
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  PartNumberImportDialog dialog(check, this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QJsonObject saved = libraryCommand(command);
  if (const QString failure = failureOf(saved); !failure.isEmpty()) {
    refused(failure);
    return;
  }
  qInfo().noquote() << QStringLiteral("My Part Numbers imported: %1 new, %2 changed")
                           .arg(countOf(saved, "new"))
                           .arg(countOf(saved, "changed"));
  load();
  emit listChanged();
}

void MyPartNumbersBox::exportList() {
  const QString title = tr("Export Part Numbers");
  const QString suggested = QDir(startFolder(DialogGroup::Export)).filePath(QStringLiteral("part-numbers.csv"));
  QString path = dialogSaveFileName(this, title, suggested, tr("CSV files (*.csv)"));
  if (path.isEmpty()) {
    return;
  }
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QStringLiteral(".csv");
  }
  const QJsonObject list =
      libraryCommand({{QStringLiteral("cmd"), QStringLiteral("my_part_numbers")}, {QStringLiteral("csv"), true}});
  if (const QString failure = failureOf(list); !failure.isEmpty()) {
    sheetWarning(this, title, failure);
    return;
  }
  QSaveFile file(path);
  const QByteArray bytes = textOf(list, "csv").toUtf8();
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("My Part Numbers not exported: %1").arg(file.errorString());
    sheetCritical(this, title, file.errorString());
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  qInfo().noquote() << QStringLiteral("My Part Numbers exported: %1").arg(QDir::toNativeSeparators(path));
}

void MyPartNumbersBox::removeSupplier() {
  const QTableWidgetItem* name = m_suppliers->item(m_suppliers->currentRow(), 0);
  if (name == nullptr) {
    return;
  }
  const QString shown = name->text();
  const QString supplier = name->data(kSupplierRole).toString();
  QMessageBox ask(QMessageBox::Warning, tr("Remove Part Numbers"),
                  tr("Remove all part numbers of %1 from My Part Numbers? Undo does not bring them back.").arg(shown),
                  QMessageBox::Cancel, this);
  QPushButton* remove = ask.addButton(tr("&Remove"), QMessageBox::DestructiveRole);
  ask.setDefaultButton(QMessageBox::Cancel);
  prepareModal(&ask);
  execDialog(&ask);
  if (ask.clickedButton() != remove) {
    return;
  }
  const QJsonObject answer = libraryCommand(
      {{QStringLiteral("cmd"), QStringLiteral("remove_my_part_numbers")}, {QStringLiteral("supplier"), supplier}});
  if (const QString failure = failureOf(answer); !failure.isEmpty()) {
    sheetWarning(this, tr("Remove Part Numbers"), failure);
    return;
  }
  qInfo().noquote() << QStringLiteral("My Part Numbers removed: %1, %2").arg(shown).arg(countOf(answer, "removed"));
  load();
  emit listChanged();
}

} // namespace mitcad
