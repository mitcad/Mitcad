// SPDX-License-Identifier: MIT
// The Parameter Table on the sheet (mitcad#8220;
// app/command-notes/parameter-table.md, docs/user-guide/outputs.md
// "Parameter Table"). Which parameters a table lists and what its cells say
// is the model's (core/model-api/src/drawing_annotations/parameter_table.rs);
// here: Rows in the tool's options and in the panel of a table on the sheet,
// and with Chosen the design's parameters with a check each.
#include "DrawingTools.hpp"
#include "DrawingWorkspace.hpp"
#include "ParameterReferences.hpp"

#include "../browser/DocumentHost.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"

#include <algorithm>
#include <exception>
#include <functional>

#include <QComboBox>
#include <QDebug>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHash>
#include <QJsonArray>
#include <QLabel>
#include <QScrollBar>
#include <QSizePolicy>
#include <QTimer>
#include <QTreeWidget>
#include <QTreeWidgetItem>

namespace mitcad {
namespace drawings {

namespace {

const QString kParameterTool = QStringLiteral("drawing.parameter_table");
constexpr int kMostRows = 8; // in sight at once, more scroll

// A list of names with a check each, as high as its rows, worked out each
// time the layout asks as a table's Column Order is (mitcad#4758).
class CheckList : public QTreeWidget {
public:
  CheckList() {
    setColumnCount(1);
    setHeaderHidden(true);
    setRootIsDecorated(false);
    panel::setCompactIndentation(this, panel::Indent::Flat);
    setUniformRowHeights(true);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    // A panel list never scrolls sideways (mitcad#5543).
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setTextElideMode(Qt::ElideRight);
  }

  QSize sizeHint() const override { return {QTreeWidget::sizeHint().width(), rowsHeight()}; }
  QSize minimumSizeHint() const override { return {QTreeWidget::minimumSizeHint().width(), rowsHeight()}; }

private:
  int rowsHeight() const {
    const int row = topLevelItemCount() > 0 ? sizeHintForRow(0) : fontMetrics().height();
    return row * std::clamp(topLevelItemCount(), 1, kMostRows) + 2 * frameWidth();
  }
};

} // namespace

void DrawingWorkspace::addParameterChecks(int id, const QString& name, const QStringList& checked,
                                          const std::function<void(const QStringList&)>& changed) {
  QList<ParameterEntry> entries;
  try {
    entries = parameterEntries(readModel().queryArray(QStringLiteral("parameters")));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Drawing parameters not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  if (entries.isEmpty()) {
    auto* none = new QLabel(tr("This design has no parameters. Add them in Edit Parameters."));
    none->setObjectName(name);
    none->setWordWrap(true);
    m_form->addRow(none);
    return;
  }
  auto* list = new CheckList;
  list->setObjectName(name);
  list->setToolTip(tr("The parameters the table lists"));
  QTreeWidgetItem* current = nullptr;
  for (const ParameterEntry& entry : std::as_const(entries)) {
    auto* row = new QTreeWidgetItem(list, {entry.name});
    row->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
    row->setCheckState(0, checked.contains(entry.name) ? Qt::Checked : Qt::Unchecked);
    row->setToolTip(0, QStringLiteral("%1 = %2").arg(entry.name, entry.value));
    if (m_parameterChecksOf == id && entry.name == m_parameterCheck) {
      current = row;
    }
  }
  // Its label above it and the list across the panel, as Column Order.
  m_form->addRow(new QLabel(tr("Parameters")));
  m_form->addRow(list);
  if (current != nullptr) {
    // Built again after a check: the same row current, the list scrolled as
    // it was, so that the next one is checked where it was seen.
    list->setCurrentItem(current);
    QTimer::singleShot(0, list, [list, top = m_parameterChecksTop] {
      list->doItemsLayout();
      list->verticalScrollBar()->setValue(top);
    });
  }
  connect(list, &QTreeWidget::itemChanged, this, [this, id, list, changed](QTreeWidgetItem* item, int) {
    m_parameterChecksOf = id;
    m_parameterCheck = item->text(0);
    m_parameterChecksTop = list->verticalScrollBar()->value();
    QStringList names;
    for (int i = 0; i < list->topLevelItemCount(); ++i) {
      if (list->topLevelItem(i)->checkState(0) == Qt::Checked) {
        names << list->topLevelItem(i)->text(0);
      }
    }
    changed(names);
  });
}

void DrawingWorkspace::addParameterToolRows() {
  if (auto* rows = m_panel->findChild<QComboBox*>(QStringLiteral("drawingOption_rows"))) {
    rows->setToolTip(tr("Which of the design's parameters the table lists"));
  }
  const DrawingToolDef* tool = drawingTool(kParameterTool);
  if (tool == nullptr ||
      optionValue(*tool, m_options.value(kParameterTool), QStringLiteral("rows")) != QStringLiteral("chosen")) {
    return;
  }
  // The names checked before; one that the design no longer has gets no row
  // here and is left out at the click (withoutGoneParameters).
  const QStringList before =
      m_options.value(kParameterTool).value(QStringLiteral("parameters")).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  addParameterChecks(0, QStringLiteral("drawingOption_parameters"), before, [this](const QStringList& names) {
    m_options[kParameterTool].insert(QStringLiteral("parameters"), names.join(QLatin1Char('\n')));
    qDebug().noquote() << QStringLiteral("Drawing option parameters: %1").arg(names.join(QStringLiteral(", ")));
  });
}

QHash<QString, QString> DrawingWorkspace::withoutGoneParameters(QHash<QString, QString> options) {
  const QString key = QStringLiteral("parameters");
  const QStringList checked = options.value(key).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  if (checked.isEmpty()) {
    return options;
  }
  QList<ParameterEntry> entries;
  try {
    entries = parameterEntries(readModel().queryArray(QStringLiteral("parameters")));
  } catch (const std::exception& e) {
    // Not known which are gone: the model says what is wrong with them.
    qWarning().noquote() << QStringLiteral("Drawing parameters not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return options;
  }
  QStringList kept;
  for (const QString& name : checked) {
    if (std::any_of(entries.cbegin(), entries.cend(),
                    [&name](const ParameterEntry& entry) { return entry.name == name; })) {
      kept << name;
    }
  }
  options.insert(key, kept.join(QLatin1Char('\n')));
  return options;
}

void DrawingWorkspace::fillParameterTableRows(int id, const QJsonObject& json) {
  const QJsonObject shown = json.value(QStringLiteral("parameter_table")).toObject();
  const QString chosen = shown.value(QStringLiteral("rows")).toString(QStringLiteral("user"));
  auto* rows = new QComboBox;
  rows->setObjectName(QStringLiteral("drawingTableParameterRows"));
  rows->setToolTip(tr("Which of the design's parameters the table lists"));
  for (const auto& [value, label] : parameterRowChoices()) {
    rows->addItem(label, value);
  }
  rows->setCurrentIndex(std::max(0, rows->findData(chosen)));
  const auto send = [this, id](const QJsonObject& edit) { editAnnotation(parameterTableEdit(m_drawing, id, edit)); };
  connect(rows, &QComboBox::currentIndexChanged, this, [rows, chosen, send] {
    const QString next = rows->currentData().toString();
    if (next != chosen) {
      send({{QStringLiteral("rows"), next}});
    }
  });
  m_form->addRow(tr("Rows"), rows);
  if (chosen != QStringLiteral("chosen")) {
    return;
  }
  QStringList checked;
  for (const QJsonValue& name : shown.value(QStringLiteral("parameters")).toArray()) {
    checked << name.toString();
  }
  addParameterChecks(id, QStringLiteral("drawingTableParameters"), checked, [id, send](const QStringList& names) {
    qDebug().noquote() << QStringLiteral("Drawing table %1 parameters: %2").arg(id).arg(names.join(QStringLiteral(", ")));
    send({{QStringLiteral("parameters"), QJsonArray::fromStringList(names)}});
  });
}

} // namespace drawings
} // namespace mitcad
