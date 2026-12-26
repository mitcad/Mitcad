// SPDX-License-Identifier: MIT
#include "NestPartsDialog.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QSpinBox>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include <utility>
#include <vector>

#include "../framework/Dialogs.hpp"
#include "CamLengthBox.hpp"

namespace mitcad::cam {
namespace {

// The file's texts in the context NestParts, where lupdate records them
// too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(NestParts)
};

// The stock size, spacing and clearance a nest starts with: the last ones
// chosen, else a common sheet of plywood.
const char* const kWidthKey = "cam/nestWidth";
const char* const kHeightKey = "cam/nestHeight";
const char* const kSpacingKey = "cam/nestSpacing";
const char* const kEdgeKey = "cam/nestEdge";

// A grain choice: the values `nest_parts` takes, the first one's text
// standing for "left out".
QComboBox* grainBox(const QString& name, const QList<std::pair<QString, QString>>& choices, const QString& tooltip) {
  auto* box = new QComboBox;
  box->setObjectName(name);
  for (const auto& [value, text] : choices) {
    box->addItem(text, value);
  }
  box->setToolTip(tooltip);
  return box;
}

// A row of the stock table.
struct StockRow {
  CamLengthBox* width = nullptr;
  CamLengthBox* height = nullptr;
  QSpinBox* count = nullptr;
  QComboBox* grain = nullptr;
};

QList<std::pair<QString, QString>> stockGrains() {
  return {{QStringLiteral("width"), Text::tr("Along the width")},
          {QStringLiteral("height"), Text::tr("Along the height")}};
}

} // namespace

std::optional<NestPartsChoice> askNestParts(QWidget* parent, const QList<NestPartRow>& parts,
                                            const QStringList& selected, const QList<NestOffcut>& offcuts,
                                            const QList<NestTemplate>& templates, const QString& unit) {
  // A length in the design's unit, from `low` to `high` mm.
  const auto lengthBox = [&unit](const QString& name, double low, double high, double value, const QString& tooltip) {
    auto* box = new CamLengthBox(low, high, 1, 1.0, unit);
    box->setObjectName(name);
    box->setMillimetres(value);
    box->setToolTip(tooltip);
    return box;
  };
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("nestPartsDialog"));
  dialog.setWindowTitle(Text::tr("Nest Parts"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("The parts are laid out on stock sheets of one thickness for the CNC router, "
                                    "each lying on its largest flat face. Each sheet gets a milling setup of its "
                                    "own, and Export Nest PDF… writes a page per sheet."));
  about->setWordWrap(true);
  column->addWidget(about);

  // The parts: a check, the name, the copies and the grain.
  auto* table = new QTableWidget(static_cast<int>(parts.size()), 3);
  table->setObjectName(QStringLiteral("nestPartsParts"));
  table->setHorizontalHeaderLabels({Text::tr("Part"), Text::tr("Copies"), Text::tr("Grain")});
  table->verticalHeader()->hide();
  table->setSelectionMode(QAbstractItemView::NoSelection);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  bool anySelected = false;
  for (const NestPartRow& part : parts) {
    anySelected = anySelected || selected.contains(part.body + QLatin1Char('|') + part.occurrence);
  }
  struct PartWidgets {
    const NestPartRow* part = nullptr;
    QCheckBox* check = nullptr;
    QSpinBox* copies = nullptr;
    QComboBox* grain = nullptr;
  };
  std::vector<PartWidgets> rows;
  const QList<std::pair<QString, QString>> partGrains = {
      {QString(), Text::tr("As set on the part")},
      {QStringLiteral("length"), Text::tr("Along its length")},
      {QStringLiteral("width"), Text::tr("Along its width")},
      {QStringLiteral("free"), Text::tr("None: free to turn")},
  };
  for (int i = 0; i < parts.size(); ++i) {
    const NestPartRow& part = parts.at(i);
    auto* check = new QCheckBox(part.name);
    check->setObjectName(QStringLiteral("nestPartsPart%1").arg(i + 1));
    check->setChecked(!anySelected || selected.contains(part.body + QLatin1Char('|') + part.occurrence));
    auto* copies = new QSpinBox;
    copies->setObjectName(QStringLiteral("nestPartsCopies%1").arg(i + 1));
    copies->setRange(1, 1000);
    copies->setToolTip(Text::tr("How many of this part are cut"));
    QComboBox* grain = grainBox(QStringLiteral("nestPartsGrain%1").arg(i + 1), partGrains,
                                Text::tr("Which way the part's grain runs: a panel's own, or free to turn when "
                                         "none is set"));
    table->setCellWidget(i, 0, check);
    table->setCellWidget(i, 1, copies);
    table->setCellWidget(i, 2, grain);
    rows.push_back({&part, check, copies, grain});
  }
  table->resizeColumnsToContents();
  table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  column->addWidget(table, 1);

  // The stock sizes: a row each.
  QSettings settings;
  auto* stockTable = new QTableWidget(0, 4);
  stockTable->setObjectName(QStringLiteral("nestPartsStocks"));
  stockTable->setHorizontalHeaderLabels(
      {Text::tr("Width"), Text::tr("Height"), Text::tr("Sheets"), Text::tr("Grain")});
  stockTable->verticalHeader()->hide();
  stockTable->setSelectionMode(QAbstractItemView::NoSelection);
  stockTable->setEditTriggers(QAbstractItemView::NoEditTriggers);
  std::vector<StockRow> stocks;
  const auto addStock = [stockTable, &stocks, &lengthBox](double width, double height) {
    const int row = stockTable->rowCount();
    stockTable->insertRow(row);
    StockRow stock;
    stock.width = lengthBox(QStringLiteral("nestPartsStockWidth%1").arg(row + 1), 1.0, 100000.0, width,
                            Text::tr("The stock sheet's width, along X"));
    stock.height = lengthBox(QStringLiteral("nestPartsStockHeight%1").arg(row + 1), 1.0, 100000.0, height,
                             Text::tr("The stock sheet's height, along Y"));
    stock.count = new QSpinBox;
    stock.count->setObjectName(QStringLiteral("nestPartsStockCount%1").arg(row + 1));
    stock.count->setRange(0, 10000);
    stock.count->setSpecialValueText(Text::tr("As needed"));
    stock.count->setToolTip(Text::tr("How many sheets of this size there are"));
    stock.grain = grainBox(QStringLiteral("nestPartsStockGrain%1").arg(row + 1), stockGrains(),
                           Text::tr("Which way the sheet's grain runs"));
    stockTable->setCellWidget(row, 0, stock.width);
    stockTable->setCellWidget(row, 1, stock.height);
    stockTable->setCellWidget(row, 2, stock.count);
    stockTable->setCellWidget(row, 3, stock.grain);
    stocks.push_back(stock);
  };
  addStock(settings.value(QString::fromLatin1(kWidthKey), 2440.0).toDouble(),
           settings.value(QString::fromLatin1(kHeightKey), 1220.0).toDouble());
  stockTable->resizeColumnsToContents();
  column->addWidget(new QLabel(Text::tr("Stock sheets of the job's thickness:")));
  column->addWidget(stockTable);
  auto* addRow = new QPushButton(Text::tr("&Add Stock Size"));
  addRow->setObjectName(QStringLiteral("nestPartsAddStock"));
  addRow->setToolTip(Text::tr("Adds another sheet size of the same thickness"));
  QObject::connect(addRow, &QPushButton::clicked, &dialog, [addStock] { addStock(1220.0, 610.0); });
  auto* stockButtons = new QHBoxLayout;
  stockButtons->addWidget(addRow);
  stockButtons->addStretch(1);
  column->addLayout(stockButtons);

  // The offcut, the clearances, the thickness and the template.
  auto* form = new QFormLayout;
  column->addLayout(form);
  auto* offcut = new QComboBox;
  offcut->setObjectName(QStringLiteral("nestPartsOffcut"));
  offcut->setToolTip(Text::tr("A closed sketch profile drawn round an offcut: it is filled before new sheets"));
  offcut->addItem(Text::tr("None"), -1);
  for (int i = 0; i < offcuts.size(); ++i) {
    offcut->addItem(offcuts.at(i).label, i);
  }
  QComboBox* offcutGrain =
      grainBox(QStringLiteral("nestPartsOffcutGrain"), stockGrains(), Text::tr("Which way the offcut's grain runs"));
  CamLengthBox* spacing = lengthBox(QStringLiteral("nestPartsSpacing"), 0.0, 1000.0,
                                    settings.value(QString::fromLatin1(kSpacingKey), 6.0).toDouble(),
                                    Text::tr("The room between parts: at least the cutter's diameter"));
  CamLengthBox* edge = lengthBox(QStringLiteral("nestPartsEdge"), 0.0, 1000.0,
                                 settings.value(QString::fromLatin1(kEdgeKey), 10.0).toDouble(),
                                 Text::tr("The room between the parts and the stock's edges"));
  CamLengthBox* thickness =
      lengthBox(QStringLiteral("nestPartsThickness"), 0.0, 1000.0, 0.0,
                Text::tr("The stock's thickness; parts of another thickness are listed and not nested"));
  thickness->setSpecialValueText(Text::tr("The parts' most common"));
  auto* setup = new QComboBox;
  setup->setObjectName(QStringLiteral("nestPartsTemplate"));
  setup->setToolTip(Text::tr("A setup whose machine and operations each sheet's new setup copies"));
  setup->addItem(Text::tr("None"), 0);
  for (const NestTemplate& t : templates) {
    setup->addItem(t.name, t.id);
  }
  form->addRow(Text::tr("&Offcut"), offcut);
  form->addRow(Text::tr("Offcut &grain"), offcutGrain);
  form->addRow(Text::tr("S&pacing"), spacing);
  form->addRow(Text::tr("&Edge clearance"), edge);
  form->addRow(Text::tr("&Thickness"), thickness);
  form->addRow(Text::tr("&Copy setup from"), setup);
  QObject::connect(offcut, &QComboBox::currentIndexChanged, &dialog,
                   [offcut, offcutGrain] { offcutGrain->setEnabled(offcut->currentData().toInt() >= 0); });
  offcutGrain->setEnabled(false);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(Text::tr("Nest"));
  ok->setObjectName(QStringLiteral("nestPartsOk"));
  const auto update = [&rows, ok] {
    bool any = false;
    for (const PartWidgets& row : rows) {
      any = any || row.check->isChecked();
    }
    ok->setEnabled(any);
  };
  for (const PartWidgets& row : rows) {
    QObject::connect(row.check, &QCheckBox::toggled, &dialog, update);
  }
  update();
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  column->addWidget(buttons);
  dialog.resize(620, 620);
  qDebug().noquote() << QStringLiteral("Nest Parts dialog opened: %1 part(s)").arg(parts.size());
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }

  NestPartsChoice choice;
  for (const PartWidgets& row : rows) {
    if (!row.check->isChecked()) {
      continue;
    }
    QJsonObject part{{QStringLiteral("body"), row.part->body}, {QStringLiteral("count"), row.copies->value()}};
    if (!row.part->occurrence.isEmpty()) {
      part.insert(QStringLiteral("occurrence"), row.part->occurrence);
    }
    const QString grain = row.grain->currentData().toString();
    if (!grain.isEmpty()) {
      part.insert(QStringLiteral("grain"), grain);
    }
    choice.parts.append(part);
    choice.copies += row.copies->value();
  }
  for (const StockRow& stock : stocks) {
    QJsonObject value{{QStringLiteral("kind"), QStringLiteral("rectangle")},
                      {QStringLiteral("width"), stock.width->millimetres()},
                      {QStringLiteral("height"), stock.height->millimetres()},
                      {QStringLiteral("grain"), stock.grain->currentData().toString()}};
    if (stock.count->value() > 0) {
      value.insert(QStringLiteral("count"), stock.count->value());
    }
    choice.stocks.append(value);
  }
  const int chosenOffcut = offcut->currentData().toInt();
  if (chosenOffcut >= 0 && chosenOffcut < offcuts.size()) {
    choice.stocks.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("offcut")},
                                     {QStringLiteral("sketch"), offcuts.at(chosenOffcut).sketch},
                                     {QStringLiteral("region"), offcuts.at(chosenOffcut).region},
                                     {QStringLiteral("grain"), offcutGrain->currentData().toString()}});
  }
  choice.spacing = spacing->millimetres();
  choice.edge = edge->millimetres();
  choice.thickness = thickness->millimetres();
  choice.templateSetup = setup->currentData().toInt();
  if (!stocks.empty()) {
    settings.setValue(QString::fromLatin1(kWidthKey), stocks.front().width->millimetres());
    settings.setValue(QString::fromLatin1(kHeightKey), stocks.front().height->millimetres());
  }
  settings.setValue(QString::fromLatin1(kSpacingKey), choice.spacing);
  settings.setValue(QString::fromLatin1(kEdgeKey), choice.edge);
  return choice;
}

} // namespace mitcad::cam
