// SPDX-License-Identifier: MIT
// Saw Plan… and Edit Saw Plan… (Make › Saw, app/command-notes/saw-plan.md).
#include "SawTools.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <map>
#include <memory>
#include <vector>

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QTableWidget>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "SawText.hpp"

namespace mitcad::saw {
namespace {

// The sheet and the saw a new plan starts with: the last ones used.
const char* const kWidthKey = "saw/sheetWidth";
const char* const kLengthKey = "saw/sheetLength";
const char* const kKerfKey = "saw/kerf";
const char* const kTrimKey = "saw/trim";

enum Column { kName, kSize, kPlaced, kCount, kGrain, kState, kColumns };

// A sheet size's row.
struct StockRow {
  LengthField* width = nullptr;
  LengthField* length = nullptr;
  QSpinBox* count = nullptr;
  LengthField* thickness = nullptr;
  QPushButton* remove = nullptr;
};

// A part's row, or a part no longer there (`item` only).
struct PartRow {
  QString body;
  bool rectangle = true;
  QTreeWidgetItem* item = nullptr;
  QSpinBox* count = nullptr;
  QComboBox* grain = nullptr;
};

// What was chosen of a part by hand, kept when the list is filled again.
struct Chosen {
  bool cut = true;
  int count = 0;
  QString grain;
};

QComboBox* grainBox(const QString& name) {
  auto* box = new QComboBox;
  box->setObjectName(name);
  box->setAccessibleName(sheetstock::grainWords());
  box->setToolTip(Text::tr("Which side of the part runs along the sheet's length, where the grain runs"));
  box->addItem(Text::tr("Free to turn"), QStringLiteral("free"));
  box->addItem(Text::tr("Along its length"), QStringLiteral("length"));
  box->addItem(Text::tr("Along its width"), QStringLiteral("width"));
  return box;
}

void keep(const char* key, const LengthField* field) {
  if (const std::optional<double> length = field->millimetres()) {
    QSettings().setValue(QString::fromLatin1(key), *length);
  }
}

} // namespace

QString editPlan(QWidget* parent, DocumentHost& host, const QString& drawing, const HoverBodies& hover) {
  const QString unit = host.model().lengthUnit();
  const bool fresh = drawing.isEmpty();
  const auto read = [&host, &drawing, fresh]() -> QJsonObject {
    return fresh ? host.model().queryObject({{QStringLiteral("query"), QStringLiteral("saw_plan_parts")}})
                 : host.model().queryObject(
                       {{QStringLiteral("query"), QStringLiteral("saw_plan")}, {QStringLiteral("drawing"), drawing}});
  };
  QJsonObject plan;
  try {
    plan = read();
  } catch (const std::exception& e) {
    host.showStatus(modelMessage(QString::fromUtf8(e.what())), NoticeLevel::Error);
    return {};
  }

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("sawPlanDialog"));
  dialog.setWindowTitle(fresh ? Text::tr("Saw Plan") : Text::tr("Edit Saw Plan"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("The sheet parts are laid out for straight cuts from edge to edge, on the fewest "
                                    "sheets. Each thickness and material gets sheets of its own. Uncheck a part made "
                                    "of other material: it is listed, not cut."));
  about->setWordWrap(true);
  column->addWidget(about);

  // Solids that are plates but no sheet parts yet.
  auto* plates = new QWidget;
  auto* platesRow = new QHBoxLayout(plates);
  platesRow->setContentsMargins(0, 0, 0, 0);
  auto* platesText = new QLabel;
  platesText->setObjectName(QStringLiteral("sawPlanPlates"));
  platesText->setWordWrap(true);
  setWarningStyleSheet(platesText);
  auto* convert = new QPushButton(Text::tr("Convert Solids to Sheet Parts…"));
  convert->setObjectName(QStringLiteral("sawPlanConvert"));
  convert->setAutoDefault(false);
  platesRow->addWidget(platesText, 1);
  platesRow->addWidget(convert);
  column->addWidget(plates);

  // The parts.
  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("sawPlanParts"));
  tree->setColumnCount(kColumns);
  tree->setHeaderLabels({Text::tr("Part"), Text::tr("Size"), Text::tr("In Design"), Text::tr("Count"),
                         sheetstock::grainWords(), Text::tr("State")});
  tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  column->addWidget(tree, 1);
  auto* none = new QLabel(Text::tr("The design has no visible sheet parts to saw. Convert its plates to sheet parts, "
                                   "or make parts on the Sheet Parts tab."));
  none->setObjectName(QStringLiteral("sawPlanNone"));
  none->setWordWrap(true);
  column->addWidget(none);

  // The sheets.
  column->addWidget(new QLabel(Text::tr("Sheets to cut from:")));
  auto* stockTable = new QTableWidget(0, 5);
  stockTable->setObjectName(QStringLiteral("sawPlanStocks"));
  stockTable->setHorizontalHeaderLabels(
      {Text::tr("Width"), Text::tr("Length"), sheetstock::sheetsWords(), Text::tr("Thickness"), QString()});
  stockTable->verticalHeader()->hide();
  stockTable->setSelectionMode(QAbstractItemView::NoSelection);
  stockTable->setEditTriggers(QAbstractItemView::NoEditTriggers);
  stockTable->setMaximumHeight(130);
  column->addWidget(stockTable);
  auto* addRow = new QPushButton(Text::tr("&Add Sheet Size"));
  addRow->setObjectName(QStringLiteral("sawPlanAddStock"));
  addRow->setAutoDefault(false);
  addRow->setToolTip(Text::tr("Adds another sheet size to cut from"));
  auto* stockButtons = new QHBoxLayout;
  stockButtons->addWidget(addRow);
  stockButtons->addStretch(1);
  column->addLayout(stockButtons);

  // The saw.
  auto* form = new QFormLayout;
  auto* kerf = new LengthField(QStringLiteral("sawPlanKerf"), 0.0, 50.0, unit, sheetstock::kerfWords(),
                               Text::tr("The width the saw blade takes away"));
  auto* trim = new LengthField(QStringLiteral("sawPlanTrim"), 0.0, 500.0, unit, Text::tr("Edge trim"),
                               Text::tr("What is sawn off each edge of a sheet first"));
  auto* narrow = new LengthField(QStringLiteral("sawPlanNarrow"), 0.0, 1000.0, unit, Text::tr("Warn below"),
                                 Text::tr("A strip left over narrower than this is warned about: the sheets must "
                                          "then be exactly their size"));
  form->addRow(sheetstock::kerfWords(), kerf);
  form->addRow(Text::tr("Edge trim"), trim);
  form->addRow(Text::tr("Warn below"), narrow);
  column->addLayout(form);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("sawPlanProblem"));
  column->addWidget(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("sawPlanOk"));
  column->addWidget(buttons);

  std::vector<PartRow> rows;
  std::vector<StockRow> stocks;
  const auto update = [&] {
    bool any = false;
    for (const PartRow& row : rows) {
      any = any || (row.count != nullptr && row.item->checkState(kName) == Qt::Checked);
    }
    QString problem;
    const auto look = [&problem](const LengthField* field) {
      problem = problem.isEmpty() ? field->problem() : problem;
    };
    for (const StockRow& stock : stocks) {
      look(stock.width);
      look(stock.length);
      look(stock.thickness);
    }
    look(kerf);
    look(trim);
    look(narrow);
    ok->setEnabled(sheetstock::showProblem(wrong, problem) && any);
    ok->setToolTip(any ? QString() : Text::tr("Check at least one part to saw"));
  };

  // The stock rows.
  int made = 0;
  const auto showRemove = [&stocks] {
    for (const StockRow& stock : stocks) {
      stock.remove->setEnabled(stocks.size() > 1);
    }
  };
  const auto addStock = [&](const QJsonObject& value) {
    const int row = stockTable->rowCount();
    stockTable->insertRow(row);
    const QString number = QString::number(++made);
    StockRow stock;
    stock.width = new LengthField(QStringLiteral("sawPlanStockWidth") + number, 1.0, 100000.0, unit,
                                  Text::tr("Width"), Text::tr("The sheet's width, across the grain"));
    stock.length = new LengthField(QStringLiteral("sawPlanStockLength") + number, 1.0, 100000.0, unit,
                                   Text::tr("Length"),
                                   Text::tr("The sheet's length: the grain runs along the longer side"));
    stock.width->setLength(value.value(QStringLiteral("width")));
    stock.length->setLength(value.value(QStringLiteral("height")));
    stock.count = sheetstock::sheetsBox(QStringLiteral("sawPlanStockCount") + number);
    stock.count->setValue(value.value(QStringLiteral("count")).toInt());
    stock.thickness = new LengthField(QStringLiteral("sawPlanStockThickness") + number, 0.01, 1000.0, unit,
                                      Text::tr("Thickness"), Text::tr("Only for parts of this thickness"));
    stock.thickness->setEmptyText(Text::tr("Any"));
    stock.thickness->setLength(value.value(QStringLiteral("thickness")));
    stock.remove = new QPushButton(Text::tr("Remove"));
    stock.remove->setObjectName(QStringLiteral("sawPlanStockRemove") + number);
    stock.remove->setAutoDefault(false);
    stock.remove->setToolTip(Text::tr("Takes this sheet size off the list"));
    stockTable->setCellWidget(row, 0, stock.width);
    stockTable->setCellWidget(row, 1, stock.length);
    stockTable->setCellWidget(row, 2, stock.count);
    stockTable->setCellWidget(row, 3, stock.thickness);
    stockTable->setCellWidget(row, 4, stock.remove);
    for (const LengthField* field : {stock.width, stock.length, stock.thickness}) {
      QObject::connect(field, &LengthField::lengthChanged, &dialog, update);
    }
    QObject::connect(
        stock.remove, &QPushButton::clicked, &dialog,
        [&, button = stock.remove] {
          const auto at = std::find_if(stocks.begin(), stocks.end(),
                                       [button](const StockRow& other) { return other.remove == button; });
          if (at == stocks.end() || stocks.size() < 2) {
            return;
          }
          const int index = static_cast<int>(at - stocks.begin());
          stocks.erase(at);
          stockTable->removeRow(index);
          showRemove();
          update();
        },
        Qt::QueuedConnection);
    stocks.push_back(stock);
    showRemove();
  };
  QSettings settings;
  const auto last = [&settings](const char* key, const QJsonValue& otherwise) {
    const QVariant kept = settings.value(QString::fromLatin1(key));
    return kept.isValid() ? QJsonValue(kept.toDouble()) : otherwise;
  };
  for (const QJsonValue& value : plan.value(QStringLiteral("stocks")).toArray()) {
    QJsonObject stock = value.toObject();
    if (fresh) {
      stock[QStringLiteral("width")] = last(kWidthKey, stock.value(QStringLiteral("width")));
      stock[QStringLiteral("height")] = last(kLengthKey, stock.value(QStringLiteral("height")));
    }
    addStock(stock);
  }
  stockTable->resizeColumnsToContents();
  stockTable->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  stockTable->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Stretch);
  stockTable->horizontalHeader()->setSectionResizeMode(3, QHeaderView::Stretch);
  QObject::connect(addRow, &QPushButton::clicked, &dialog, [&] {
    addStock({{QStringLiteral("width"), stocks.empty() ? QJsonValue(1220.0) : stocks.back().width->length()},
              {QStringLiteral("height"), stocks.empty() ? QJsonValue(2440.0) : stocks.back().length->length()}});
    stocks.back().width->setFocus(Qt::OtherFocusReason);
    update();
  });
  kerf->setLength(fresh ? last(kKerfKey, plan.value(QStringLiteral("kerf"))) : plan.value(QStringLiteral("kerf")));
  trim->setLength(fresh ? last(kTrimKey, plan.value(QStringLiteral("trim"))) : plan.value(QStringLiteral("trim")));
  narrow->setLength(plan.value(QStringLiteral("narrow")));

  // The part rows, grouped by thickness and material as they are sawn.
  std::map<QString, Chosen> byHand;
  const auto fillParts = [&] {
    for (const PartRow& row : rows) {
      if (row.count != nullptr) {
        byHand[row.body] = {row.item->checkState(kName) == Qt::Checked, row.count->value(),
                            row.grain->currentData().toString()};
      }
    }
    const QSignalBlocker quiet(tree);
    rows.clear();
    tree->clear();
    std::map<std::pair<double, QString>, QList<QJsonObject>> groups;
    QList<QJsonObject> gone;
    const auto sort = [&](const QString& key) {
      for (const QJsonValue& value : plan.value(key).toArray()) {
        QJsonObject part = value.toObject();
        part.insert(QStringLiteral("new"), key != QStringLiteral("parts"));
        if (part.contains(QStringLiteral("problem"))) {
          gone.append(part);
          continue;
        }
        const double thickness = std::round(part.value(QStringLiteral("thickness")).toDouble() * 1000.0) / 1000.0;
        groups[{thickness, part.value(QStringLiteral("material")).toString()}].append(part);
      }
    };
    sort(QStringLiteral("parts"));
    sort(QStringLiteral("not_in_plan"));
    const auto add = [&](const QString& title, const QList<QJsonObject>& members, bool offered) {
      auto* group = new QTreeWidgetItem(tree);
      group->setText(kName, title);
      group->setFirstColumnSpanned(true);
      for (const QJsonObject& part : members) {
        PartRow row;
        row.body = part.value(QStringLiteral("body")).toString();
        row.rectangle = part.value(QStringLiteral("rectangle")).toBool(true);
        row.item = new QTreeWidgetItem(group);
        row.item->setText(kName, part.value(QStringLiteral("name")).toString());
        row.item->setData(kName, Qt::UserRole, row.body);
        if (!offered) {
          const QString problem = modelMessage(userText(part.value(QStringLiteral("problem")).toString()));
          row.item->setText(kState, problem);
          row.item->setToolTip(kState, problem);
          row.item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
          rows.push_back(row);
          continue;
        }
        const QString number = QString::number(rows.size() + 1);
        const int quantity = part.value(QStringLiteral("quantity")).toInt();
        row.item->setText(kSize, sizeText(part.value(QStringLiteral("length")).toDouble(),
                                          part.value(QStringLiteral("width")).toDouble(), unit));
        row.item->setText(kPlaced, QString::number(quantity));
        row.item->setTextAlignment(kPlaced, Qt::AlignRight | Qt::AlignVCenter);
        QString state;
        if (!row.rectangle) {
          state = Text::tr("Not a rectangle: checked, the rectangle around it is sawn");
        } else if (part.value(QStringLiteral("bent")).toBool()) {
          state = Text::tr("Bent: checked, its Flat Pattern is sawn");
        } else if (part.value(QStringLiteral("new")).toBool()) {
          state = Text::tr("New in the design");
        }
        row.item->setText(kState, state);
        row.item->setToolTip(kState, state);
        const auto hand = byHand.find(row.body);
        const bool known = hand != byHand.end();
        row.item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
        const bool cut = known ? hand->second.cut : !part.value(QStringLiteral("left_out")).toBool();
        row.item->setCheckState(kName, cut ? Qt::Checked : Qt::Unchecked);
        row.count = new QSpinBox;
        row.count->setObjectName(QStringLiteral("sawPlanCount") + number);
        row.count->setAccessibleName(Text::tr("Count"));
        row.count->setRange(0, 100000);
        row.count->setSpecialValueText(Text::tr("As in the design"));
        row.count->setToolTip(Text::tr("How many are sawn"));
        row.count->setValue(known ? hand->second.count : part.value(QStringLiteral("count")).toInt());
        row.grain = grainBox(QStringLiteral("sawPlanGrain") + number);
        row.grain->setCurrentIndex(std::max(
            0, row.grain->findData(known ? hand->second.grain : part.value(QStringLiteral("grain")).toString())));
        tree->setItemWidget(row.item, kCount, row.count);
        tree->setItemWidget(row.item, kGrain, row.grain);
        rows.push_back(row);
      }
      group->setFlags(offered ? Qt::ItemIsEnabled | Qt::ItemIsUserCheckable | Qt::ItemIsAutoTristate
                              : Qt::ItemFlags(Qt::ItemIsEnabled));
      group->setExpanded(true);
    };
    for (const auto& [key, members] : groups) {
      add(groupText(key.second, key.first, unit), members, true);
    }
    if (!gone.isEmpty()) {
      add(Text::tr("Cannot be sawn"), gone, false);
    }
    tree->setVisible(!rows.empty());
    none->setVisible(rows.empty());
    for (int c = 0; c < kColumns; ++c) {
      tree->resizeColumnToContents(c);
    }
    const int left = plan.value(QStringLiteral("plates_to_convert")).toInt();
    plates->setVisible(left > 0);
    platesText->setText(Text::tr("Solids that are plates but not sheet parts, not in the plan: %1.").arg(left));
    update();
    qDebug().noquote() << QStringLiteral("Saw plan dialog lists %1 part(s), %2 plate(s) to convert")
                              .arg(rows.size())
                              .arg(left);
  };
  fillParts();
  QObject::connect(tree, &QTreeWidget::itemChanged, &dialog, update);
  QObject::connect(tree, &QTreeWidget::itemSelectionChanged, &dialog, [&] {
    QStringList bodies;
    for (const QTreeWidgetItem* item : tree->selectedItems()) {
      const QString body = item->data(kName, Qt::UserRole).toString();
      if (!body.isEmpty()) {
        bodies << body;
      }
    }
    if (hover) {
      hover(bodies);
    }
  });
  QObject::connect(convert, &QPushButton::clicked, &dialog, [&] {
    if (!convertSolids(&dialog, host, {}, hover)) {
      return;
    }
    try {
      plan = read();
      fillParts();
    } catch (const std::exception& e) {
      sheetstock::showProblem(wrong, modelMessage(QString::fromUtf8(e.what())));
    }
  });
  for (const LengthField* field : {kerf, trim, narrow}) {
    QObject::connect(field, &LengthField::lengthChanged, &dialog, update);
  }
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  dialog.resize(860, 760);
  qDebug().noquote() << QStringLiteral("Saw Plan dialog opened");
  QString uid;
  // A refusal (a part larger than every sheet) is said in the dialog, whose
  // choices stay.
  while (uid.isEmpty() && execDialog(&dialog) == QDialog::Accepted) {
    QJsonArray parts;
    for (const PartRow& row : rows) {
      if (row.count == nullptr) {
        continue;
      }
      const bool cut = row.item->checkState(kName) == Qt::Checked;
      QJsonObject part{{QStringLiteral("body"), row.body},
                       {QStringLiteral("grain"), row.grain->currentData().toString()}};
      if (row.count->value() > 0) {
        part.insert(QStringLiteral("count"), row.count->value());
      }
      if (!cut) {
        part.insert(QStringLiteral("left_out"), true);
      }
      if (cut && !row.rectangle) {
        part.insert(QStringLiteral("around"), true);
      }
      parts.append(part);
    }
    QJsonArray sheets;
    for (const StockRow& stock : stocks) {
      QJsonObject value{{QStringLiteral("width"), stock.width->length()},
                        {QStringLiteral("height"), stock.length->length()}};
      if (stock.count->value() > 0) {
        value.insert(QStringLiteral("count"), stock.count->value());
      }
      if (const QJsonValue only = stock.thickness->length(); !only.isNull()) {
        value.insert(QStringLiteral("thickness"), only);
      }
      sheets.append(value);
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("plan_saw_cuts")},
                        {QStringLiteral("stocks"), sheets},
                        {QStringLiteral("kerf"), kerf->length()},
                        {QStringLiteral("trim"), trim->length()},
                        {QStringLiteral("narrow"), narrow->length()},
                        {QStringLiteral("parts"), parts}};
    if (!fresh) {
      command.insert(QStringLiteral("drawing"), drawing);
    }
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      if (!host.lastCancelled()) {
        const QString why = modelMessage(host.lastError());
        qDebug().noquote() << QStringLiteral("Saw plan refused: %1").arg(logname::text(why));
        sheetstock::showProblem(wrong, why);
      }
      continue;
    }
    uid = result.value(QStringLiteral("drawing")).toVariant().toString();
    keep(kWidthKey, stocks.front().width);
    keep(kLengthKey, stocks.front().length);
    keep(kKerfKey, kerf);
    keep(kTrimKey, trim);
    tellPlan(host, result);
  }
  if (hover) {
    hover({});
  }
  return uid;
}

} // namespace mitcad::saw
