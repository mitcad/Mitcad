// SPDX-License-Identifier: MIT
#include "NestPartsDialog.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QSpinBox>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include <algorithm>
#include <functional>
#include <vector>

#include "../framework/Dialogs.hpp"
#include "../framework/LengthField.hpp"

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

// Kept for the next nest, mm; an expression belongs to its design.
void keep(const char* key, const LengthField* field) {
  if (const std::optional<double> length = field->millimetres()) {
    QSettings().setValue(QString::fromLatin1(key), *length);
  }
}

// The choice with this data, else the first.
void choose(QComboBox* box, const QJsonValue& data) {
  box->setCurrentIndex(std::max(0, box->findData(data.toString())));
}

// A row of the stock table.
struct StockRow {
  LengthField* width = nullptr;
  LengthField* height = nullptr;
  QSpinBox* count = nullptr;
  QComboBox* grain = nullptr;
};

} // namespace

std::optional<NestPartsChoice> askNestParts(QWidget* parent, const QList<NestPartRow>& parts,
                                            const QStringList& selected, const QList<sheetstock::Offcut>& offcuts,
                                            const QList<NestTemplate>& templates, const QString& unit,
                                            const QJsonObject& edited) {
  // The parts of a nest to nest again, by "body|occurrence".
  QHash<QString, QJsonObject> had;
  for (const QJsonValue& value : edited.value(QStringLiteral("parts")).toArray()) {
    const QJsonObject part = value.toObject();
    had.insert(part.value(QStringLiteral("body")).toString() + QLatin1Char('|') +
                   part.value(QStringLiteral("occurrence")).toString(),
               part);
  }
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("nestPartsDialog"));
  dialog.setWindowTitle(Text::tr("Nest Parts"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("The components are laid out on stock sheets of one thickness for the CNC router, "
                                    "each lying on its largest flat face. Each sheet gets a milling setup of its "
                                    "own, and Export Nest PDF… writes a page per sheet."));
  about->setWordWrap(true);
  column->addWidget(about);

  // The parts: a check, the name, the copies and the grain.
  auto* table = new QTableWidget(static_cast<int>(parts.size()), 3);
  table->setObjectName(QStringLiteral("nestPartsParts"));
  table->setHorizontalHeaderLabels({Text::tr("Component"), Text::tr("Copies"), sheetstock::grainWords()});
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
    QJsonValue face; // the machined face a nest nested again chose
  };
  std::vector<PartWidgets> rows;
  for (int i = 0; i < parts.size(); ++i) {
    const NestPartRow& part = parts.at(i);
    auto* check = new QCheckBox(part.name);
    check->setObjectName(QStringLiteral("nestPartsPart%1").arg(i + 1));
    const QString key = part.body + QLatin1Char('|') + part.occurrence;
    check->setChecked(edited.isEmpty() ? (!anySelected && !part.reference) || selected.contains(key)
                                       : had.contains(key));
    auto* copies = new QSpinBox;
    copies->setObjectName(QStringLiteral("nestPartsCopies%1").arg(i + 1));
    copies->setRange(1, 1000);
    copies->setToolTip(Text::tr("How many of this component are cut"));
    QComboBox* grain = sheetstock::partGrainBox(QStringLiteral("nestPartsGrain%1").arg(i + 1));
    if (had.contains(key)) {
      copies->setValue(had.value(key).value(QStringLiteral("count")).toInt(1));
      choose(grain, had.value(key).value(QStringLiteral("grain")));
    }
    table->setCellWidget(i, 0, check);
    table->setCellWidget(i, 1, copies);
    table->setCellWidget(i, 2, grain);
    rows.push_back({&part, check, copies, grain, had.value(key).value(QStringLiteral("face"))});
  }
  table->resizeColumnsToContents();
  table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  column->addWidget(table, 1);

  // The stock sizes: a row each.
  QSettings settings;
  auto* stockTable = new QTableWidget(0, 4);
  stockTable->setObjectName(QStringLiteral("nestPartsStocks"));
  stockTable->setHorizontalHeaderLabels(
      {sheetstock::widthWords(), sheetstock::heightWords(), sheetstock::sheetsWords(), sheetstock::grainWords()});
  stockTable->verticalHeader()->hide();
  stockTable->setSelectionMode(QAbstractItemView::NoSelection);
  stockTable->setEditTriggers(QAbstractItemView::NoEditTriggers);
  std::vector<StockRow> stocks;
  // Told of a changed field, once it is known what it changes.
  std::function<void()> changed;
  const auto addStock = [stockTable, &stocks, &unit, &changed, &dialog](const QJsonValue& width,
                                                                        const QJsonValue& height) {
    const int row = stockTable->rowCount();
    stockTable->insertRow(row);
    StockRow stock;
    stock.width = sheetstock::widthField(QStringLiteral("nestPartsStockWidth%1").arg(row + 1), unit);
    stock.height = sheetstock::heightField(QStringLiteral("nestPartsStockHeight%1").arg(row + 1), unit);
    stock.width->setLength(width);
    stock.height->setLength(height);
    stock.count = sheetstock::sheetsBox(QStringLiteral("nestPartsStockCount%1").arg(row + 1));
    stock.grain = sheetstock::sheetGrainBox(QStringLiteral("nestPartsStockGrain%1").arg(row + 1));
    stockTable->setCellWidget(row, 0, stock.width);
    stockTable->setCellWidget(row, 1, stock.height);
    stockTable->setCellWidget(row, 2, stock.count);
    stockTable->setCellWidget(row, 3, stock.grain);
    for (LengthField* field : {stock.width, stock.height}) {
      QObject::connect(field, &LengthField::lengthChanged, &dialog, [&changed] {
        if (changed) {
          changed();
        }
      });
    }
    stocks.push_back(stock);
  };
  QJsonObject hadOffcut;
  for (const QJsonValue& value : edited.value(QStringLiteral("stocks")).toArray()) {
    const QJsonObject stock = value.toObject();
    if (stock.value(QStringLiteral("kind")).toString() == QStringLiteral("offcut")) {
      hadOffcut = stock;
      continue;
    }
    addStock(stock.value(QStringLiteral("width")), stock.value(QStringLiteral("height")));
    stocks.back().count->setValue(stock.value(QStringLiteral("count")).toInt());
    choose(stocks.back().grain, stock.value(QStringLiteral("grain")));
  }
  if (stocks.empty()) {
    addStock(settings.value(QString::fromLatin1(kWidthKey), 2440.0).toDouble(),
             settings.value(QString::fromLatin1(kHeightKey), 1220.0).toDouble());
  }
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
  QComboBox* offcut = sheetstock::offcutBox(QStringLiteral("nestPartsOffcut"), offcuts);
  QComboBox* offcutGrain = sheetstock::sheetGrainBox(QStringLiteral("nestPartsOffcutGrain"));
  offcutGrain->setAccessibleName(Text::tr("Offcut grain"));
  offcutGrain->setToolTip(Text::tr("Which way the offcut's grain runs"));
  LengthField* spacing = sheetstock::spacingField(QStringLiteral("nestPartsSpacing"), unit, true);
  spacing->setMillimetres(settings.value(QString::fromLatin1(kSpacingKey), 6.0).toDouble());
  LengthField* edge = sheetstock::edgeField(QStringLiteral("nestPartsEdge"), unit);
  edge->setMillimetres(settings.value(QString::fromLatin1(kEdgeKey), 10.0).toDouble());
  auto* thickness =
      new LengthField(QStringLiteral("nestPartsThickness"), 0.01, 1000.0, unit, Text::tr("Thickness"),
                      Text::tr("The stock's thickness; components of another thickness are listed and not nested. "
                               "Left empty it is the components' own, also when they change"));
  thickness->setEmptyText(Text::tr("The components' most common"));
  if (!edited.isEmpty()) {
    spacing->setLength(edited.value(QStringLiteral("spacing")));
    edge->setLength(edited.value(QStringLiteral("edge")));
    thickness->setLength(edited.value(QStringLiteral("thickness")));
    sheetstock::chooseOffcut(offcut, offcuts, hadOffcut);
    choose(offcutGrain, hadOffcut.value(QStringLiteral("grain")));
  }
  auto* setup = new QComboBox;
  setup->setObjectName(QStringLiteral("nestPartsTemplate"));
  setup->setToolTip(Text::tr("A setup whose machine and operations each sheet's new setup copies"));
  setup->addItem(Text::tr("None"), 0);
  for (const NestTemplate& t : templates) {
    setup->addItem(t.name, t.id);
  }
  form->addRow(sheetstock::offcutWords(), offcut);
  form->addRow(Text::tr("Offcut grain"), offcutGrain);
  form->addRow(sheetstock::spacingWords(), spacing);
  form->addRow(sheetstock::edgeWords(), edge);
  form->addRow(Text::tr("Thickness"), thickness);
  form->addRow(Text::tr("&Copy setup from"), setup);
  QObject::connect(offcut, &QComboBox::currentIndexChanged, &dialog,
                   [offcut, offcutGrain] { offcutGrain->setEnabled(offcut->currentData().toInt() >= 0); });
  offcutGrain->setEnabled(offcut->currentData().toInt() >= 0);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("nestPartsProblem"));
  column->addWidget(wrong);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(Text::tr("Nest"));
  ok->setObjectName(QStringLiteral("nestPartsOk"));
  const auto update = [&rows, &stocks, spacing, edge, thickness, wrong, ok] {
    bool any = false;
    for (const PartWidgets& row : rows) {
      any = any || row.check->isChecked();
    }
    QString problem;
    const auto look = [&problem](const LengthField* field) {
      problem = problem.isEmpty() ? field->problem() : problem;
    };
    for (const StockRow& stock : stocks) {
      look(stock.width);
      look(stock.height);
    }
    look(spacing);
    look(edge);
    look(thickness);
    ok->setEnabled(sheetstock::showProblem(wrong, problem) && any);
  };
  changed = update;
  for (LengthField* field : {spacing, edge, thickness}) {
    QObject::connect(field, &LengthField::lengthChanged, &dialog, update);
  }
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
    if (row.face.isString()) {
      part.insert(QStringLiteral("face"), row.face);
    }
    choice.parts.append(part);
    choice.copies += row.copies->value();
  }
  for (const StockRow& stock : stocks) {
    QJsonObject value{{QStringLiteral("kind"), QStringLiteral("rectangle")},
                      {QStringLiteral("width"), stock.width->length()},
                      {QStringLiteral("height"), stock.height->length()},
                      {QStringLiteral("grain"), stock.grain->currentData().toString()}};
    if (stock.count->value() > 0) {
      value.insert(QStringLiteral("count"), stock.count->value());
    }
    choice.stocks.append(value);
  }
  if (QJsonObject from = sheetstock::offcutOf(offcut, offcuts); !from.isEmpty()) {
    from.insert(QStringLiteral("kind"), QStringLiteral("offcut"));
    from.insert(QStringLiteral("grain"), offcutGrain->currentData().toString());
    choice.stocks.append(from);
  }
  choice.spacing = spacing->length();
  choice.edge = edge->length();
  choice.thickness = thickness->length();
  choice.templateSetup = setup->currentData().toInt();
  if (!stocks.empty()) {
    keep(kWidthKey, stocks.front().width);
    keep(kHeightKey, stocks.front().height);
  }
  keep(kSpacingKey, spacing);
  keep(kEdgeKey, edge);
  return choice;
}

} // namespace mitcad::cam
