// SPDX-License-Identifier: MIT
// A custom table's panel and its edits on the sheet (mitcad#5430, GitHub
// mitcad/Mitcad#1721; app/COMMANDS.md "Drawing: Bold, Italic, Underline and
// Custom Table", docs/user-guide.md "Custom tables"). The table is the
// model's sheet note with a `table` (core/model-leaves/src/drawing/custom_table_def.rs);
// every change here is one `edit_drawing_annotation` with its
// `custom_table_edit`, so one undo step:
//
// - The panel shows one cell, the one last clicked on the sheet (the first
//   for a table selected anew): its Text, Style (Bold, Italic, Underline)
//   and Alignment (its column's, or Left, Center or Right of its own), its
//   column's Alignment and Width (mm), its row's Height (mm), and the
//   buttons that add a row above or below it, a column left or right of it,
//   or delete its row or column (off for a table's last one).
// - On the sheet (DrawingSheetView): a click on a cell of the table selected
//   alone shows that cell here; a double-click types its text in place; the
//   cell's column's right border and its row's lower border are dragged.
#include "DrawingSheetView.hpp"
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <cmath>
#include <optional>

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QGridLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Numbers.hpp"

namespace mitcad {
namespace drawings {

namespace {

// A choice list with its entry `current` chosen (the first when none is).
QComboBox* choiceBox(const QList<QPair<QString, QString>>& choices, const QString& current) {
  auto* box = new QComboBox;
  for (const auto& [value, label] : choices) {
    box->addItem(label, value);
  }
  box->setCurrentIndex(std::max(0, box->findData(current)));
  return box;
}

QList<QPair<QString, QString>> alignChoices() {
  return {{QStringLiteral("left"), DrawingWorkspace::tr("Left")},
          {QStringLiteral("center"), DrawingWorkspace::tr("Center")},
          {QStringLiteral("right"), DrawingWorkspace::tr("Right")}};
}

QString sizeText(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble(), 'g', 6) : QString();
}

} // namespace

QWidget* DrawingWorkspace::textStyleChecks(const QJsonObject& style, const QString& name,
                                           const std::function<void(const QJsonValue&)>& changed) {
  auto* row = new QWidget;
  row->setObjectName(name);
  // One under the other, as a table's Header Style (mitcad#5247), so that
  // they fit a narrow panel in every language.
  auto* layout = new QVBoxLayout(row);
  layout->setContentsMargins(0, 0, 0, 0);
  auto* bold = new QCheckBox(tr("Bold"));
  auto* italic = new QCheckBox(tr("Italic"));
  auto* underline = new QCheckBox(tr("Underline"));
  bold->setObjectName(name + QStringLiteral("Bold"));
  italic->setObjectName(name + QStringLiteral("Italic"));
  underline->setObjectName(name + QStringLiteral("Underline"));
  bold->setChecked(style.value(QStringLiteral("bold")).toBool());
  italic->setChecked(style.value(QStringLiteral("italic")).toBool());
  underline->setChecked(style.value(QStringLiteral("underline")).toBool());
  for (QCheckBox* check : {bold, italic, underline}) {
    layout->addWidget(check);
    connect(check, &QCheckBox::toggled, row, [bold, italic, underline, changed] {
      changed(textStyleValue(bold->isChecked(), italic->isChecked(), underline->isChecked()));
    });
  }
  return row;
}

void DrawingWorkspace::fillCustomTablePanel(int id, const QJsonObject& json) {
  const QJsonObject table = json.value(QStringLiteral("table")).toObject();
  const QJsonArray columns = table.value(QStringLiteral("columns")).toArray();
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  if (columns.isEmpty() || rows.isEmpty()) {
    return;
  }
  // The cell shown stays while the panel is filled again after an edit (in
  // the table, when a row or a column went); the first for another table.
  if (m_tableCellAnnotation != id) {
    m_tableCellAnnotation = id;
    m_tableCellRow = 0;
    m_tableCellColumn = 0;
  }
  m_tableCellRow = std::clamp(m_tableCellRow, 0, static_cast<int>(rows.size()) - 1);
  m_tableCellColumn = std::clamp(m_tableCellColumn, 0, static_cast<int>(columns.size()) - 1);
  const int row = m_tableCellRow;
  const int column = m_tableCellColumn;
  m_sheetView->setTableColumn(id, QString::number(column));
  m_sheetView->setTableRow(id, row);
  const QJsonObject columnJson = columns.at(column).toObject();
  const QJsonObject rowJson = rows.at(row).toObject();
  const QJsonObject cell = rowJson.value(QStringLiteral("cells")).toArray().at(column).toObject();
  const auto named = [](QWidget* widget, const char* name) {
    widget->setObjectName(QString::fromLatin1(name));
    return widget;
  };
  const auto edit = [this, id](const QJsonObject& change) {
    editAnnotation(customTableEdit(m_drawing, id, change));
  };
  const auto cellEdit = [edit, row, column](const QString& key, const QJsonValue& value) {
    edit({{QStringLiteral("cells"),
           QJsonArray{QJsonObject{{QStringLiteral("row"), row}, {QStringLiteral("column"), column}, {key, value}}}}});
  };
  qDebug().noquote() << QStringLiteral("Drawing table %1 panel cell %2,%3").arg(id).arg(row + 1).arg(column + 1);

  m_form->addRow(tr("Cell"),
                 named(new QLabel(tr("Row %1, Column %2").arg(row + 1).arg(column + 1)), "drawingTableCell"));
  const QString shownText = cell.value(QStringLiteral("text")).toString();
  auto* text = new QLineEdit(shownText);
  text->setToolTip(tr("A double-click on the cell types it there too"));
  connect(text, &QLineEdit::editingFinished, this, [cellEdit, text, shownText] {
    if (text->text() != shownText) {
      cellEdit(QStringLiteral("text"), text->text());
    }
  });
  m_form->addRow(tr("Text"), named(text, "drawingTableCellText"));
  m_form->addRow(tr("Style"), textStyleChecks(cell.value(QStringLiteral("style")).toObject(),
                                              QStringLiteral("drawingTableCellStyle"),
                                              [cellEdit](const QJsonValue& style) {
                                                cellEdit(QStringLiteral("style"), style);
                                              }));
  // Its own alignment, or its column's (null).
  QList<QPair<QString, QString>> cellAligns = alignChoices();
  cellAligns.prepend({QString(), tr("Column's")});
  const QString shownCellAlign = cell.value(QStringLiteral("align")).toString();
  QComboBox* cellAlign = choiceBox(cellAligns, shownCellAlign);
  connect(cellAlign, &QComboBox::currentIndexChanged, this, [cellEdit, cellAlign, shownCellAlign] {
    const QString chosen = cellAlign->currentData().toString();
    if (chosen != shownCellAlign) {
      cellEdit(QStringLiteral("align"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen));
    }
  });
  m_form->addRow(tr("Alignment"), named(cellAlign, "drawingTableCellAlignment"));

  // The cell's column and row.
  const QString shownColumnAlign = columnJson.value(QStringLiteral("align")).toString(QStringLiteral("left"));
  QComboBox* columnAlign = choiceBox(alignChoices(), shownColumnAlign);
  connect(columnAlign, &QComboBox::currentIndexChanged, this, [edit, columnAlign, shownColumnAlign, column] {
    const QString chosen = columnAlign->currentData().toString();
    if (chosen != shownColumnAlign) {
      edit({{QStringLiteral("columns"),
             QJsonArray{QJsonObject{{QStringLiteral("index"), column}, {QStringLiteral("align"), chosen}}}}});
    }
  });
  m_form->addRow(tr("Column Alignment"), named(columnAlign, "drawingTableColumnAlignment"));
  // A size in millimetres typed: refused in words when it is not one.
  const auto size = [this](const QString& shown, const QString& refusal, QLineEdit* field,
                           const std::function<void(double)>& send) {
    const QString typed = field->text().trimmed();
    if (typed == shown) {
      return;
    }
    const std::optional<double> value = parsePlainNumber(typed);
    if (!value || !(*value > 0.0)) {
      setStatus(refusal.arg(typed), true);
      field->setText(shown);
      return;
    }
    send(*value);
  };
  const QString shownWidth = sizeText(columnJson.value(QStringLiteral("width")));
  auto* width = new QLineEdit(shownWidth);
  connect(width, &QLineEdit::editingFinished, this, [size, edit, width, shownWidth, column] {
    size(shownWidth, tr("A column's width is a size in millimeters, not %1."), width, [edit, column](double value) {
      edit({{QStringLiteral("columns"),
             QJsonArray{QJsonObject{{QStringLiteral("index"), column}, {QStringLiteral("width"), value}}}}});
    });
  });
  m_form->addRow(tr("Column Width (mm)"), named(width, "drawingTableColumnWidth"));
  const QString shownHeight = sizeText(rowJson.value(QStringLiteral("height")));
  auto* height = new QLineEdit(shownHeight);
  connect(height, &QLineEdit::editingFinished, this, [size, edit, height, shownHeight, row] {
    size(shownHeight, tr("A row's height is a size in millimeters, not %1."), height, [edit, row](double value) {
      edit({{QStringLiteral("rows"),
             QJsonArray{QJsonObject{{QStringLiteral("index"), row}, {QStringLiteral("height"), value}}}}});
    });
  });
  m_form->addRow(tr("Row Height (mm)"), named(height, "drawingTableRowHeight"));

  // Rows and columns added beside the cell or deleted; the panel then shows
  // the cell in the row or column added, or the one that takes the deleted
  // one's place.
  auto* buttons = new QWidget;
  buttons->setObjectName(QStringLiteral("drawingTableRowsColumns"));
  auto* grid = new QGridLayout(buttons);
  grid->setContentsMargins(0, 0, 0, 0);
  const auto button = [this, &named, grid, edit](const QString& label, const char* name, const QString& tip, int at,
                                                 const QString& key, int index, int nextRow, int nextColumn) {
    auto* push = new QPushButton(label);
    push->setToolTip(tip);
    connect(push, &QPushButton::clicked, this, [this, edit, key, index, nextRow, nextColumn] {
      m_tableCellRow = nextRow;
      m_tableCellColumn = nextColumn;
      edit({{key, index}});
    });
    grid->addWidget(named(push, name), at / 2, at % 2);
    return push;
  };
  button(tr("Insert Row Above"), "drawingTableInsertRowAbove", tr("Adds an empty row above the cell's"), 0,
         QStringLiteral("insert_row"), row, row, column);
  button(tr("Insert Row Below"), "drawingTableInsertRowBelow", tr("Adds an empty row below the cell's"), 1,
         QStringLiteral("insert_row"), row + 1, row + 1, column);
  button(tr("Insert Column Left"), "drawingTableInsertColumnLeft", tr("Adds an empty column left of the cell's"), 2,
         QStringLiteral("insert_column"), column, row, column);
  button(tr("Insert Column Right"), "drawingTableInsertColumnRight",
         tr("Adds an empty column right of the cell's"), 3, QStringLiteral("insert_column"), column + 1, row,
         column + 1);
  QPushButton* deleteRow = button(tr("Delete Row"), "drawingTableDeleteRow", tr("Deletes the cell's row"), 4,
                                  QStringLiteral("remove_row"), row, row, column);
  QPushButton* deleteColumn = button(tr("Delete Column"), "drawingTableDeleteColumn",
                                     tr("Deletes the cell's column"), 5, QStringLiteral("remove_column"), column,
                                     row, column);
  // A table keeps one row and one column at least.
  deleteRow->setEnabled(rows.size() > 1);
  deleteColumn->setEnabled(columns.size() > 1);
  if (rows.size() <= 1) {
    deleteRow->setToolTip(tr("A table keeps one row at least"));
  }
  if (columns.size() <= 1) {
    deleteColumn->setToolTip(tr("A table keeps one column at least"));
  }
  m_form->addRow(buttons);
}

void DrawingWorkspace::customTableCellChosen(int id, int row, int column) {
  if (m_tableCellAnnotation == id && m_tableCellRow == row && m_tableCellColumn == column) {
    return;
  }
  m_tableCellAnnotation = id;
  m_tableCellRow = row;
  m_tableCellColumn = column;
  fillPanel();
}

void DrawingWorkspace::customTableCellTyped(int id, int row, int column, const QString& text) {
  m_tableCellAnnotation = id;
  m_tableCellRow = row;
  m_tableCellColumn = column;
  editAnnotation(customTableEdit(
      m_drawing, id,
      {{QStringLiteral("cells"), QJsonArray{QJsonObject{{QStringLiteral("row"), row},
                                                        {QStringLiteral("column"), column},
                                                        {QStringLiteral("text"), text}}}}}));
}

void DrawingWorkspace::customTableRowResized(int id, int row, double height) {
  // To a tenth of a millimetre, as Row Height (mm) shows it.
  const double rounded = std::round(height * 10.0) / 10.0;
  editAnnotation(customTableEdit(
      m_drawing, id,
      {{QStringLiteral("rows"),
        QJsonArray{QJsonObject{{QStringLiteral("index"), row}, {QStringLiteral("height"), rounded}}}}}));
}

} // namespace drawings
} // namespace mitcad
