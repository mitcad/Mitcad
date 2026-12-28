// SPDX-License-Identifier: MIT
#include "OrderListDialog.hpp"

#include <utility>

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QModelIndex>
#include <QPushButton>
#include <QRegularExpression>
#include <QRegularExpressionValidator>
#include <QSaveFile>
#include <QSignalBlocker>
#include <QStringList>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QtLogging>

#include "../files/Libraries.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../library/PartSuppliers.hpp"
#include "../library/SupplierShops.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad::build {
namespace {

QTableWidget* newTable(const QString& name) {
  auto* table = new QTableWidget;
  table->setObjectName(name);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  table->setSelectionBehavior(QAbstractItemView::SelectRows);
  table->horizontalHeader()->setStretchLastSection(true);
  table->verticalHeader()->setVisible(false);
  mac::styleListTable(table);
  return table;
}

void setCells(QTableWidget* table, int row, const QStringList& cells, const QString& toolTip) {
  for (int c = 0; c < cells.size(); ++c) {
    auto* item = new QTableWidgetItem(cells.at(c));
    item->setToolTip(toolTip);
    table->setItem(row, c, item);
  }
}

// The table emptied, with its column headings and as many rows.
void reset(QTableWidget* table, const QStringList& columns, int rows) {
  table->setRowCount(0);
  table->clear();
  table->setColumnCount(static_cast<int>(columns.size()));
  table->setHorizontalHeaderLabels(columns);
  table->setRowCount(rows);
}

// Return in a line's packs goes on to the next field, as Tab does, and
// presses no button of the window.
class PacksField final : public QLineEdit {
public:
  using QLineEdit::QLineEdit;

protected:
  void keyPressEvent(QKeyEvent* event) override {
    if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
      event->accept();
      focusNextChild();
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
};

// Suppliers a UI test takes as ones whose part numbers mean packs, by their
// ids separated by commas (tools/ui-order-list-test.sh).
QStringList testPackSuppliers() {
  return qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")
             ? QStringList()
             : qEnvironmentVariable("MITCAD_TEST_PACK_SUPPLIERS").split(QLatin1Char(','), Qt::SkipEmptyParts);
}

} // namespace

OrderListDialog::OrderListDialog(const QJsonArray& rows, const QString& design, const QString& folder, Choose choose,
                                 QWidget* parent)
    : QDialog(parent), m_rows(rows), m_design(design), m_folder(folder), m_choose(std::move(choose)) {
  setObjectName(QStringLiteral("orderListDialog"));
  setWindowTitle(tr("Order List"));
  resize(860, 560);
  auto* layout = new QVBoxLayout(this);

  auto* top = new QHBoxLayout;
  m_suppliers = new QComboBox;
  m_suppliers->setObjectName(QStringLiteral("orderListSupplier"));
  m_suppliers->setToolTip(tr("The supplier the parts are ordered from"));
  auto* supplierLabel = new QLabel(tr("&Supplier:"));
  supplierLabel->setBuddy(m_suppliers);
  top->addWidget(supplierLabel);
  top->addWidget(m_suppliers);
  top->addStretch(1);
  layout->addLayout(top);

  m_packsNote = new QLabel;
  m_packsNote->setObjectName(QStringLiteral("orderListPacksNote"));
  m_packsNote->setWordWrap(true);
  m_packsNote->setTextFormat(Qt::PlainText);
  layout->addWidget(m_packsNote);

  m_lines = newTable(QStringLiteral("orderListLines"));
  // Tab goes through the fields and drop-downs in the cells.
  m_lines->setTabKeyNavigation(false);
  layout->addWidget(m_lines, 3);
  m_note = new QLabel;
  m_note->setObjectName(QStringLiteral("orderListNote"));
  m_note->setWordWrap(true);
  m_note->setTextFormat(Qt::PlainText);
  layout->addWidget(m_note);
  m_problem = new QLabel;
  m_problem->setObjectName(QStringLiteral("orderListProblem"));
  m_problem->setWordWrap(true);
  m_problem->setTextFormat(Qt::PlainText);
  m_problem->setStyleSheet(QStringLiteral("color: %1").arg(noticeColor(NoticeLevel::Error, palette()).name()));
  m_problem->setVisible(false);
  layout->addWidget(m_problem);

  // The parts to buy that the supplier does not sell.
  m_leftOutHeading = new QLabel;
  m_leftOutHeading->setObjectName(QStringLiteral("orderListLeftOutHeading"));
  m_leftOutHeading->setTextFormat(Qt::PlainText);
  layout->addWidget(m_leftOutHeading);
  m_leftOut = newTable(QStringLiteral("orderListLeftOut"));
  layout->addWidget(m_leftOut, 2);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  m_copy = buttons->addButton(tr("&Copy"), QDialogButtonBox::ActionRole);
  m_copy->setObjectName(QStringLiteral("orderListCopy"));
  m_save = buttons->addButton(tr("Save as CS&V…"), QDialogButtonBox::ActionRole);
  m_save->setObjectName(QStringLiteral("orderListSaveCsv"));
  m_upload = buttons->addButton(tr("Save for &Upload…"), QDialogButtonBox::ActionRole);
  m_upload->setObjectName(QStringLiteral("orderListUpload"));
  m_upload->setToolTip(tr("Saves the list in the form the supplier's web shop reads"));
  mac::styleDialogButtons(buttons);
  layout->addWidget(buttons);

  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_copy, &QPushButton::clicked, this, &OrderListDialog::copy);
  connect(m_save, &QPushButton::clicked, this, &OrderListDialog::saveCsv);
  connect(m_upload, &QPushButton::clicked, this, &OrderListDialog::saveUpload);
  connect(m_suppliers, &QComboBox::currentIndexChanged, this, [this] {
    m_supplier = m_suppliers->currentData().toString();
    m_problem->setVisible(false);
    refresh();
  });
  // A double click or Return on a line's product page opens it.
  connect(m_lines, &QAbstractItemView::activated, this, &OrderListDialog::openPages);
  refresh();
  mac::styleDialog(this);
}

void OrderListDialog::setRows(const QJsonArray& rows) {
  m_rows = rows;
  m_problem->setVisible(false);
  refresh();
}

void OrderListDialog::showProblem(const QString& message) {
  refresh();
  m_problem->setText(message);
  m_problem->setVisible(true);
  qInfo().noquote() << QStringLiteral("Order list problem: %1").arg(logname::text(message));
}

QJsonObject OrderListDialog::ask(const QString& supplier, const QJsonObject& extra) const {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("order_list")},
                      {QStringLiteral("rows"), m_rows},
                      {QStringLiteral("supplier"), supplier},
                      {QStringLiteral("region"), chosenRegion()},
                      {QStringLiteral("shops"), QJsonArray::fromStringList(preferredShops())}};
  QJsonArray packs;
  const QMap<QString, QJsonObject> typed = m_packs.value(supplier);
  for (const QJsonObject& given : typed) {
    packs.append(given);
  }
  command.insert(QStringLiteral("packs"), packs);
  if (const QStringList byPack = testPackSuppliers(); !byPack.isEmpty()) {
    command.insert(QStringLiteral("pack_suppliers"), QJsonArray::fromStringList(byPack));
  }
  for (auto it = extra.constBegin(); it != extra.constEnd(); ++it) {
    command.insert(it.key(), it.value());
  }
  return libraryCommand(command);
}

void OrderListDialog::refresh(bool fill) {
  if (fill) {
    // The fields are made again: a cleared one has My Part Numbers' packs
    // again (mitcad#6391).
    for (QMap<QString, QJsonObject>& typed : m_packs) {
      typed.removeIf([](QMap<QString, QJsonObject>::iterator given) {
        return given.value().value(QStringLiteral("packs")).toInt() == 0;
      });
    }
  }
  QJsonObject answer = ask(m_supplier);
  if (!m_supplier.isEmpty() && answer.contains(QStringLiteral("error"))) {
    // The supplier went with the last part that named it.
    m_supplier.clear();
    answer = ask(m_supplier);
  }
  const QString error =
      answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
  m_list = orderListData(answer);
  {
    const QSignalBlocker blocker(m_suppliers);
    m_suppliers->clear();
    for (const OrderSupplierChoice& supplier : std::as_const(m_list.suppliers)) {
      m_suppliers->addItem(supplier.name, supplier.id);
    }
    m_suppliers->setCurrentIndex(m_suppliers->findData(m_list.supplier));
    m_suppliers->setEnabled(m_suppliers->count() > 0);
  }
  const bool byPack = m_list.numbersArePacks;
  m_packsNote->setText(tr("The part numbers of %1 are packs, not pieces. The Packs column is filled in from Pieces in "
                          "Pack of My Part Numbers. Type how many packs to order of the other articles: the product "
                          "page tells how many pieces a pack has.")
                           .arg(m_list.supplierName));
  m_packsNote->setVisible(byPack);
  m_copy->setToolTip(byPack ? tr("Copies the part numbers, packs and designations as CSV")
                            : tr("Copies the part numbers, pieces and designations as CSV"));
  m_save->setToolTip(byPack ? tr("Saves the part numbers, packs and designations as a CSV file")
                            : tr("Saves the part numbers, pieces and designations as a CSV file"));
  if (fill) {
    fillLines();
    fillLeftOut();
  }
  // What waits for a choice or its packs, and what the product pages need.
  QStringList notes;
  if (m_list.unresolved > 0) {
    notes << tr("%n part(s) have several articles: choose one in the Part Number column to order them.", nullptr,
                m_list.unresolved);
  }
  if (m_list.withoutPacks > 0) {
    notes << tr("%n article(s) without packs: not ordered until you type them.", nullptr, m_list.withoutPacks);
  }
  if (m_list.supplier.isEmpty()) {
    notes << tr("No supplier is known for any of the parts shown.");
  } else if (chosenRegion().isEmpty()) {
    notes << tr("Choose your region in Preferences › Suppliers to get product pages.");
  }
  m_note->setText(notes.join(QLatin1Char('\n')));
  m_note->setVisible(!notes.isEmpty());
  m_copy->setEnabled(m_list.lines() > 0);
  m_save->setEnabled(m_list.lines() > 0);
  m_upload->setVisible(!m_list.forms.isEmpty());
  // An upload file has no room for what it leaves out.
  m_upload->setEnabled(m_list.lines() > 0 && m_list.withoutPacks == 0);
  if (!error.isEmpty()) {
    m_problem->setText(modelMessage(error));
    m_problem->setVisible(true);
    qWarning().noquote() << QStringLiteral("Order list not made: %1").arg(logname::text(error));
  }
  // For UI tests: what the list holds.
  qInfo().noquote() << QStringLiteral("Order list: %1, %2 line(s), %3 unresolved, %4 left out")
                           .arg(m_list.supplierName.isEmpty() ? QStringLiteral("no supplier") : m_list.supplierName,
                                QString::number(m_list.lines()),
                                QString::number(m_list.unresolved + m_list.withoutPacks),
                                QString::number(m_list.leftOut.size()));
  for (const OrderRow& row : std::as_const(m_list.rows)) {
    if (row.unresolved) {
      qInfo().noquote() << QStringLiteral("Order list unresolved: %1 x %2, %3 articles")
                               .arg(QString::number(row.pieces), row.designation, QString::number(row.articles.size()));
      continue;
    }
    qInfo().noquote() << QStringLiteral("Order list line: %1 x [%2] %3, %4, %5, %6")
                             .arg(QString::number(row.pieces), row.partNumber, row.designation, row.material,
                                  row.needsPacks ? QStringLiteral("no packs")
                                  : byPack       ? QStringLiteral("%1 packs").arg(row.packs)
                                                 : QStringLiteral("by the piece"),
                                  row.productUrl.isEmpty() ? QStringLiteral("no page") : row.productUrl);
  }
  for (const OrderLeftOut& part : std::as_const(m_list.leftOut)) {
    qInfo().noquote() << QStringLiteral("Order list left out: %1 x %2: %3")
                             .arg(QString::number(part.pieces), part.designation, logname::text(part.why));
  }
}

void OrderListDialog::fillLines() {
  QStringList columns{tr("Part Number"), tr("Designation"), tr("Material"), tr("Pieces")};
  const int packsColumn = m_list.numbersArePacks ? static_cast<int>(columns.size()) : -1;
  if (packsColumn >= 0) {
    columns << tr("Packs");
  }
  columns << tr("Product Page");
  reset(m_lines, columns, static_cast<int>(m_list.rows.size()));
  for (int r = 0; r < m_list.rows.size(); ++r) {
    const OrderRow& row = m_list.rows.at(r);
    const bool choice = !row.articles.isEmpty();
    // The drop-down shows the number of a part with several articles.
    QStringList cells{choice ? QString() : row.partNumber, row.designation, row.material, QString::number(row.pieces)};
    if (packsColumn >= 0) {
      cells << QString(); // the field's
    }
    cells << row.productUrl;
    setCells(m_lines, r, cells, row.parts.join(QLatin1Char('\n')));
    if (!choice) {
      continue;
    }
    auto* articles = new QComboBox;
    articles->setObjectName(QStringLiteral("orderListChoice%1").arg(r));
    articles->setAccessibleName(tr("Part Number"));
    if (row.unresolved) {
      articles->addItem(tr("Choose…"), QString());
    }
    for (const OrderArticleChoice& article : row.articles) {
      articles->addItem(article.text, article.partNumber);
    }
    if (!row.unresolved) {
      articles->addItem(tr("Choose Again"), QString());
      articles->setCurrentIndex(row.chosen);
    }
    articles->setEnabled(static_cast<bool>(m_choose));
    articles->setToolTip(m_choose ? tr("The supplier sells several articles of this part: the one to order")
                                  : tr("An article can be chosen only in the design's own window"));
    const int shown = articles->currentIndex();
    connect(articles, &QComboBox::activated, this, [this, articles, shown, choices = row.choices](int index) {
      if (index != shown && m_choose) {
        // One choice at a time: the list is read again after it.
        for (QComboBox* other : m_lines->findChildren<QComboBox*>()) {
          other->setEnabled(false);
        }
        m_choose(choices, articles->itemData(index).toString());
      }
    });
    m_lines->setCellWidget(r, 0, articles);
  }
  // After the drop-downs, so that Tab goes from one line's packs to the
  // next one's. A part without its article has no packs to give yet.
  for (int r = 0; packsColumn >= 0 && r < m_list.rows.size(); ++r) {
    if (!m_list.rows.at(r).unresolved) {
      addPacksField(r, packsColumn);
    }
  }
  m_lines->resizeColumnsToContents();
  m_lines->resizeRowsToContents();
}

void OrderListDialog::addPacksField(int row, int column) {
  const OrderRow& line = m_list.rows.at(row);
  auto* field = new PacksField;
  field->setObjectName(QStringLiteral("orderListPacks%1").arg(row));
  field->setAccessibleName(tr("Packs"));
  field->setToolTip(line.pack > 0
                        ? tr("How many packs of %n piece(s) to order for the pieces needed", nullptr, line.pack)
                        : tr("How many packs to order for the pieces needed"));
  // A whole number from 1, or nothing.
  static const QRegularExpression number(QStringLiteral("([1-9][0-9]{0,5})?"));
  field->setValidator(new QRegularExpressionValidator(number, field));
  if (line.packs > 0) {
    field->setText(QString::number(line.packs));
  }
  // At every key, so that Copy and Save have what the field shows: a
  // cleared field has no packs, also where My Part Numbers would fill it.
  connect(field, &QLineEdit::textEdited, this,
          [this, supplier = m_list.supplier, partNumber = line.partNumber, pieces = line.pieces](const QString& typed) {
            m_packs[supplier].insert(partNumber, QJsonObject{{QStringLiteral("part_number"), partNumber},
                                                             {QStringLiteral("packs"), typed.toInt()},
                                                             {QStringLiteral("pieces"), pieces}});
            // The packs are this supplier's: the list stays with it.
            m_supplier = supplier;
            m_problem->setVisible(false);
            refresh(false);
          });
  m_lines->setCellWidget(row, column, field);
}

void OrderListDialog::fillLeftOut() {
  const int count = static_cast<int>(m_list.leftOut.size());
  m_leftOutHeading->setVisible(count > 0);
  m_leftOut->setVisible(count > 0);
  m_leftOutHeading->setText(m_list.supplierName.isEmpty()
                                ? tr("%n purchased part(s) without a known supplier", nullptr, count)
                                : tr("%n purchased part(s) not ordered from %1", nullptr, count)
                                      .arg(m_list.supplierName));
  reset(m_leftOut, {tr("Designation"), tr("Pieces"), tr("Supplier"), tr("Part Number"), tr("Reason")}, count);
  for (int r = 0; r < count; ++r) {
    const OrderLeftOut& part = m_list.leftOut.at(r);
    setCells(m_leftOut, r,
             {part.designation, QString::number(part.pieces), part.supplier, part.partNumber, part.why},
             part.parts.join(QLatin1Char('\n')));
  }
  m_leftOut->resizeColumnsToContents();
}

void OrderListDialog::openPages(const QModelIndex& index) {
  if (index.column() != m_lines->columnCount() - 1 || index.row() < 0 || index.row() >= m_list.rows.size()) {
    return;
  }
  const QString url = m_list.rows.at(index.row()).productUrl;
  if (!url.isEmpty()) {
    openProductLinks(this, m_lines->viewport()->mapToGlobal(m_lines->visualRect(index).bottomLeft()), {url});
  }
}

void OrderListDialog::copy() {
  QApplication::clipboard()->setText(orderCsv(m_list));
  qInfo().noquote() << QStringLiteral("Order list copied: %1 line(s)").arg(m_list.lines());
}

QString OrderListDialog::suggested(const QString& extension) const {
  const QString design = m_design.isEmpty() ? tr("Untitled") : QFileInfo(m_design).completeBaseName();
  // "Trailer Würth": a design's lists for several suppliers side by side.
  QString name = m_list.supplierName.isEmpty() ? design : design + QLatin1Char(' ') + m_list.supplierName;
  // A supplier is any text of the design: no part of a path.
  for (const QChar bad : QStringLiteral("/\\:*?\"<>|")) {
    name.replace(bad, QLatin1Char('_'));
  }
  return QDir(dialogStartFolder(DialogGroup::Export, m_folder)).filePath(name + extension);
}

bool OrderListDialog::write(const QString& path, const QString& contents) {
  QSaveFile file(path);
  const QByteArray bytes = contents.toUtf8();
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("Order list not written: %1").arg(file.errorString());
    sheetCritical(this, tr("Save Order List"), file.errorString());
    return false;
  }
  return true;
}

void OrderListDialog::saveCsv() {
  const QString path =
      dialogSaveFileName(this, tr("Save Order List as CSV"), suggested(QStringLiteral(".csv")), tr("CSV (*.csv)"));
  if (path.isEmpty() || !write(path, orderCsv(m_list))) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  qInfo().noquote() << QStringLiteral("Order list saved as CSV: %1").arg(QDir::toNativeSeparators(path));
}

void OrderListDialog::saveUpload() {
  int chosen = 0;
  if (m_list.forms.size() > 1) {
    QMenu menu(this);
    for (int i = 0; i < m_list.forms.size(); ++i) {
      menu.addAction(m_list.forms.at(i).name)->setData(i);
    }
    const QAction* action = execMenu(&menu, m_upload->mapToGlobal(m_upload->rect().bottomLeft()));
    if (action == nullptr) {
      return;
    }
    chosen = action->data().toInt();
  }
  if (chosen >= m_list.forms.size()) {
    return;
  }
  const OrderUploadForm form = m_list.forms.at(chosen);
  const QString extension = QLatin1Char('.') + form.extension;
  const QString path = dialogSaveFileName(this, tr("Save Order List for Upload"), suggested(extension),
                                          QStringLiteral("%1 (*%2)").arg(form.name, extension));
  if (path.isEmpty()) {
    return;
  }
  // The model names the files: with the characters the shop takes, and
  // numbered when the list is longer than one file may be.
  const QFileInfo asked(path);
  const QJsonObject answer = ask(m_list.supplier, {{QStringLiteral("form"), form.id},
                                                   {QStringLiteral("file_name"), asked.completeBaseName()}});
  const QString error =
      answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
  if (!error.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Order list not written: %1").arg(logname::text(error));
    sheetCritical(this, tr("Save Order List"), modelMessage(error));
    return;
  }
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  QStringList taken;
  for (const QJsonValue& value : files) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    // The save dialog asked about the name typed; not about these.
    if (name != asked.fileName() && asked.dir().exists(name)) {
      taken << name;
    }
  }
  if (!taken.isEmpty() &&
      sheetQuestion(this, tr("Save Order List"),
                    tr("Replace the files already in the folder: %1?").arg(taken.join(QStringLiteral(", ")))) !=
          QMessageBox::Yes) {
    return;
  }
  QStringList written;
  for (const QJsonValue& value : files) {
    const QJsonObject file = value.toObject();
    const QString name = file.value(QStringLiteral("name")).toString();
    if (!write(asked.dir().filePath(name), file.value(QStringLiteral("text")).toString())) {
      return;
    }
    written << name;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  m_note->setText(tr("Saved for upload: %1").arg(written.join(QStringLiteral(", "))));
  m_note->setVisible(true);
  qInfo().noquote() << QStringLiteral("Order list saved for upload: %1").arg(written.join(QStringLiteral(", ")));
}

} // namespace mitcad::build
