// SPDX-License-Identifier: MIT
#include "NestFlatPatternsDialog.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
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
#include <vector>

#include "../framework/Dialogs.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"

namespace mitcad::drawings {
namespace {

// The file's texts in the context NestFlatPatterns, where lupdate records
// them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(NestFlatPatterns)
};

// The sheet and the clearances a new cut sheet starts with: the last ones
// chosen, mm, else a common plasma table's sheet.
const char* const kWidthKey = "drawings/nestWidth";
const char* const kHeightKey = "drawings/nestHeight";
const char* const kGapKey = "drawings/cutSheetNestGap";
const char* const kEdgeKey = "drawings/cutSheetNestEdge";

// A length kept for the next time; an expression belongs to its design.
void keep(const char* key, const LengthField* field) {
  if (const std::optional<double> length = field->millimetres()) {
    QSettings().setValue(QString::fromLatin1(key), *length);
  }
}

} // namespace

std::optional<NestChoice> askNestFlatPatterns(QWidget* parent, const QJsonArray& rows,
                                              const QList<NestCutSheet>& cutSheets, const QStringList& selected,
                                              const QList<sheetstock::Offcut>& offcuts, const QString& unit) {
  QDialog dialog(parent);
  dialog.setWindowTitle(Text::tr("Nest Flat Patterns"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("The sheet-metal components' Flat Patterns are laid out on a cut sheet, as many "
                                    "copies as chosen, where they can be moved and turned and their plasma cutting "
                                    "program written. Those that do not fit go on to further cut sheets of the same "
                                    "size."));
  about->setWordWrap(true);
  column->addWidget(about);
  // The parts: a check, the component and body, the blank's size and the
  // copies.
  auto* table = new QTableWidget(static_cast<int>(rows.size()), 5);
  table->setObjectName(QStringLiteral("nestFlatPatternsParts"));
  table->setHorizontalHeaderLabels(
      {Text::tr("Component"), Text::tr("Thickness"), Text::tr("Flat Size"), Text::tr("Copies"), Text::tr("Grain")});
  table->verticalHeader()->hide();
  table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  table->setSelectionMode(QAbstractItemView::NoSelection);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  bool anySelected = false;
  for (const QJsonValue& value : rows) {
    if (selected.contains(value.toObject().value(QStringLiteral("body")).toString())) {
      anySelected = true;
    }
  }
  struct Row {
    QString body;
    QCheckBox* check = nullptr;
    QSpinBox* copies = nullptr;
    QComboBox* grain = nullptr;
    double kerf = 0.0; // its Sheet Rules', mm; 0 for none
  };
  std::vector<Row> parts;
  int offered = 0;
  // A blank's size to a tenth of a millimetre, or as fine in another unit.
  const auto size = [&unit](double length) {
    return plainDecimal(length / lengthUnitSize(unit), millimetreUnit(unit) ? 1 : decimalsInUnit(1, unit));
  };
  for (int i = 0; i < rows.size(); ++i) {
    const QJsonObject row = rows.at(i).toObject();
    const QString body = row.value(QStringLiteral("body")).toString();
    const QString problem = row.value(QStringLiteral("problem")).toString();
    const QString name = QStringLiteral("%1 / %2").arg(row.value(QStringLiteral("component_name")).toString(),
                                                      row.value(QStringLiteral("name")).toString());
    auto* check = new QCheckBox(name);
    check->setObjectName(QStringLiteral("nestPart%1").arg(i + 1));
    auto* copies = new QSpinBox;
    copies->setObjectName(QStringLiteral("nestCopies%1").arg(i + 1));
    copies->setRange(1, 1000);
    copies->setValue(std::max(1, row.value(QStringLiteral("quantity")).toInt()));
    copies->setToolTip(Text::tr("How many of this component the cut sheet holds"));
    QComboBox* grain = sheetstock::partGrainBox(QStringLiteral("nestGrain%1").arg(i + 1));
    const bool developed = problem.isEmpty();
    check->setEnabled(developed);
    copies->setEnabled(developed);
    grain->setEnabled(developed);
    check->setChecked(developed && (!anySelected || selected.contains(body)));
    if (developed) {
      ++offered;
      table->setItem(i, 1,
                     new QTableWidgetItem(lengthToRead(row.value(QStringLiteral("thickness")).toDouble(), unit)));
      table->setItem(i, 2,
                     new QTableWidgetItem(QStringLiteral("%1 × %2")
                                              .arg(size(row.value(QStringLiteral("width")).toDouble()),
                                                   size(row.value(QStringLiteral("height")).toDouble()) +
                                                       kNoBreakSpace + unit)));
    } else {
      // Why its Flat Pattern cannot be developed.
      const QString why = mitcad::modelMessage(userText(problem));
      check->setToolTip(why);
      auto* item = new QTableWidgetItem(why);
      item->setToolTip(why);
      table->setItem(i, 2, item);
    }
    table->setCellWidget(i, 0, check);
    table->setCellWidget(i, 3, copies);
    table->setCellWidget(i, 4, grain);
    parts.push_back({body, check, copies, grain, row.value(QStringLiteral("kerf")).toDouble()});
  }
  table->resizeColumnsToContents();
  table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
  column->addWidget(table, 1);
  // The cut sheet and its material.
  auto* form = new QFormLayout;
  column->addLayout(form);
  auto* sheet = new QComboBox;
  sheet->setObjectName(QStringLiteral("nestCutSheet"));
  sheet->setToolTip(Text::tr("The cut sheet the Flat Patterns go onto: a new one or one of the design's"));
  sheet->addItem(Text::tr("New Cut Sheet"), QString());
  for (const NestCutSheet& cut : cutSheets) {
    sheet->addItem(cut.name, cut.uid);
  }
  LengthField* width = sheetstock::widthField(QStringLiteral("nestWidth"), unit);
  LengthField* height = sheetstock::heightField(QStringLiteral("nestHeight"), unit);
  QSpinBox* sheets = sheetstock::sheetsBox(QStringLiteral("nestSheets"));
  QComboBox* grain = sheetstock::sheetGrainBox(QStringLiteral("nestGrain"));
  QComboBox* offcut = sheetstock::offcutBox(QStringLiteral("nestOffcut"), offcuts);
  LengthField* gap = sheetstock::spacingField(QStringLiteral("nestGap"), unit, false);
  LengthField* edge = sheetstock::edgeField(QStringLiteral("nestEdge"), unit);
  auto* kerf = new sheetstock::KerfField(QStringLiteral("nestKerf"), unit);
  form->addRow(Text::tr("Cut &sheet"), sheet);
  form->addRow(sheetstock::widthWords(), width);
  form->addRow(sheetstock::heightWords(), height);
  form->addRow(sheetstock::sheetsWords(), sheets);
  form->addRow(sheetstock::grainWords(), grain);
  form->addRow(sheetstock::offcutWords(), offcut);
  form->addRow(sheetstock::spacingWords(), gap);
  form->addRow(sheetstock::edgeWords(), edge);
  form->addRow(sheetstock::kerfWords(), kerf);
  auto* kerfNote = new QLabel;
  kerfNote->setObjectName(QStringLiteral("nestKerfNote"));
  kerfNote->setWordWrap(true);
  form->addRow(QString(), kerfNote);
  // The fields of a new cut sheet, or of the design's chosen.
  const auto fill = [=] {
    const QString uid = sheet->currentData().toString();
    const QSettings kept;
    const double spacing = kept.value(QString::fromLatin1(kGapKey), 5.0).toDouble();
    gap->setMillimetres(spacing);
    edge->setMillimetres(kept.value(QString::fromLatin1(kEdgeKey), spacing).toDouble());
    for (const NestCutSheet& cut : cutSheets) {
      if (cut.uid != uid) {
        continue;
      }
      width->setLength(sheetstock::storedSize(cut.answer, false));
      height->setLength(sheetstock::storedSize(cut.answer, true));
      const QJsonValue room = sheetstock::storedLength(cut.answer, QStringLiteral("spacing"));
      if (!room.isNull()) {
        gap->setLength(room);
        const QJsonValue border = sheetstock::storedLength(cut.answer, QStringLiteral("edge"));
        edge->setLength(border.isNull() ? room : border);
      }
      grain->setCurrentIndex(
          std::max(0, grain->findData(cut.answer.value(QStringLiteral("grain")).toString())));
      sheetstock::chooseOffcut(offcut, offcuts, cut.answer.value(QStringLiteral("offcut")).toObject());
      kerf->setKerf(sheetstock::storedKerf(cut.answer));
      return;
    }
    width->setMillimetres(kept.value(QString::fromLatin1(kWidthKey), 2500.0).toDouble());
    height->setMillimetres(kept.value(QString::fromLatin1(kHeightKey), 1250.0).toDouble());
    kerf->setKerf(QJsonValue::Null);
  };
  fill();
  QObject::connect(sheet, &QComboBox::currentIndexChanged, &dialog, fill);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("nestProblem"));
  column->addWidget(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(Text::tr("Nest"));
  ok->setObjectName(QStringLiteral("nestFlatPatternsOk"));
  const auto update = [&, wrong, ok, kerfNote] {
    bool any = false;
    // The kerfs of the checked components' own Sheet Rules.
    QList<double> kerfs;
    for (const Row& row : parts) {
      if (row.check->isEnabled() && row.check->isChecked()) {
        any = true;
        if (!kerfs.contains(row.kerf)) {
          kerfs << row.kerf;
        }
      }
    }
    QString note;
    bool missing = false;
    if (any && kerf->fromRules()) {
      missing = kerfs.contains(0.0);
      if (missing) {
        note = Text::tr("No kerf is set in the Sheet Rules of a component: choose Own Value, or set it in the rules.");
      } else if (kerfs.size() == 1) {
        note = Text::tr("%1 in the components' Sheet Rules").arg(lengthToRead(kerfs.first(), unit));
      } else {
        note = Text::tr("The components' Sheet Rules have different kerfs: each is cut with its own.");
      }
    }
    kerfNote->setText(note);
    if (missing || kerfs.size() > 1) {
      setWarningStyleSheet(kerfNote);
    } else {
      kerfNote->setStyleSheet(QString());
    }
    kerfNote->setVisible(!note.isEmpty());
    QString problem;
    for (const LengthField* field : {width, height, gap, edge}) {
      problem = problem.isEmpty() ? field->problem() : problem;
    }
    problem = problem.isEmpty() ? kerf->problem() : problem;
    ok->setEnabled(sheetstock::showProblem(wrong, problem) && any);
  };
  for (const Row& row : parts) {
    QObject::connect(row.check, &QCheckBox::toggled, &dialog, update);
  }
  for (LengthField* field : {width, height, gap, edge}) {
    QObject::connect(field, &LengthField::lengthChanged, &dialog, update);
  }
  QObject::connect(kerf, &sheetstock::KerfField::kerfChanged, &dialog, update);
  update();
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  column->addWidget(buttons);
  dialog.resize(680, 640);
  qDebug().noquote() << QStringLiteral("Nest Flat Patterns dialog opened: %1 part(s)").arg(offered);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  NestChoice choice;
  choice.cutSheet = sheet->currentData().toString();
  const QJsonObject from = sheetstock::offcutOf(offcut, offcuts);
  choice.sheet = {{QStringLiteral("width"), width->length()},
                  {QStringLiteral("height"), height->length()},
                  {QStringLiteral("grain"), grain->currentData().toString()},
                  {QStringLiteral("offcut"), from.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(from)},
                  {QStringLiteral("kerf"), kerf->kerf()}};
  choice.nesting = {{QStringLiteral("gap"), gap->length()}, {QStringLiteral("edge"), edge->length()}};
  if (sheets->value() > 0) {
    choice.nesting.insert(QStringLiteral("sheets"), sheets->value());
  }
  for (const Row& row : parts) {
    if (row.check->isEnabled() && row.check->isChecked()) {
      QJsonObject part{{QStringLiteral("body"), row.body}, {QStringLiteral("count"), row.copies->value()}};
      if (const QString along = row.grain->currentData().toString(); !along.isEmpty()) {
        part.insert(QStringLiteral("grain"), along);
      }
      choice.bodies.append(part);
      choice.count += row.copies->value();
    }
  }
  if (choice.cutSheet.isEmpty()) {
    keep(kWidthKey, width);
    keep(kHeightKey, height);
  }
  keep(kGapKey, gap);
  keep(kEdgeKey, edge);
  kerf->remember();
  return choice;
}

} // namespace mitcad::drawings
