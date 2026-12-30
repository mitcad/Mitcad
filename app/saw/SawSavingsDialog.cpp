// SPDX-License-Identifier: MIT
// Find Savings… of a saw plan (app/command-notes/saw-plan.md).
#include "SawTools.hpp"

#include <algorithm>
#include <cmath>
#include <exception>

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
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
#include "../framework/UserText.hpp"
#include "SawText.hpp"

namespace mitcad::saw {
namespace {

enum Column { kValue, kSheets, kState, kColumns };

// A length a value can be tried for.
struct Tried {
  QString name;
  // What the user knows it by: a parameter of theirs that is this one, or
  // the dimension's place.
  QString known;
  double value = 0.0;
  // How many of the plan's components have it as a side.
  int sides = 0;
};

// The lengths given as plain values: the user's own, and the dimensions
// that are a side of the plan's components. Those the most components have
// as a side first.
QList<Tried> triedParameters(const QJsonArray& all, const QJsonObject& plan) {
  QList<Tried> tried;
  for (const QJsonValue& value : all) {
    const QJsonObject parameter = value.toObject();
    Tried one;
    one.name = parameter.value(QStringLiteral("name")).toString();
    one.value = parameter.value(QStringLiteral("value")).toDouble();
    if (parameter.value(QStringLiteral("unit")).toString() != QStringLiteral("mm") || !(one.value > 0.0) ||
        !parameter.value(QStringLiteral("dependencies")).toArray().isEmpty()) {
      continue;
    }
    for (const QJsonValue& row : plan.value(QStringLiteral("parts")).toArray()) {
      const QJsonObject part = row.toObject();
      const auto side = [&](const char* name) {
        return std::abs(part.value(QLatin1String(name)).toDouble() - one.value) < 1e-6;
      };
      if (!part.value(QStringLiteral("left_out")).toBool() && (side("length") || side("width"))) {
        one.sides += part.value(QStringLiteral("quantity")).toInt();
      }
    }
    const QString kind = parameter.value(QStringLiteral("kind")).toString();
    if (kind == QStringLiteral("model") && one.sides > 0) {
      one.known = parameter.value(QStringLiteral("comment")).toString();
      for (const QJsonValue& other : all) {
        const QJsonObject named = other.toObject();
        if (named.value(QStringLiteral("kind")).toString() == QStringLiteral("user") &&
            named.value(QStringLiteral("expression")).toString() == one.name) {
          one.known = named.value(QStringLiteral("name")).toString();
          break;
        }
      }
    } else if (kind != QStringLiteral("user")) {
      continue;
    }
    tried.append(one);
  }
  std::stable_sort(tried.begin(), tried.end(), [](const Tried& a, const Tried& b) { return a.sides > b.sides; });
  return tried;
}

} // namespace

bool findSavings(QWidget* parent, DocumentHost& host, const QString& drawing) {
  const QString unit = host.model().lengthUnit();
  QList<Tried> parameters;
  try {
    parameters = triedParameters(host.model().queryArray(QStringLiteral("parameters")),
                                 host.model().queryObject({{QStringLiteral("query"), QStringLiteral("saw_plan")},
                                                           {QStringLiteral("drawing"), drawing}}));
  } catch (const std::exception& e) {
    host.showStatus(modelMessage(QString::fromUtf8(e.what())), NoticeLevel::Error);
    return false;
  }
  if (parameters.isEmpty()) {
    host.showStatus(Text::tr("The design has no length parameter of its own to try. Add one in Edit Parameters and "
                             "use it in the parts' sizes."),
                    NoticeLevel::Error);
    return false;
  }

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("sawSavingsDialog"));
  dialog.setWindowTitle(Text::tr("Find Savings"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("Each value of the parameter is tried and the plan laid out with it. The design "
                                    "changes only when you use a value."));
  about->setWordWrap(true);
  column->addWidget(about);
  auto* form = new QFormLayout;
  auto* parameter = new QComboBox;
  parameter->setObjectName(QStringLiteral("sawSavingsParameter"));
  parameter->setToolTip(Text::tr("The parameter whose values are tried"));
  for (const Tried& one : parameters) {
    const QString shown = one.known.isEmpty() ? one.name : QStringLiteral("%1 · %2").arg(one.name, one.known);
    parameter->addItem(QStringLiteral("%1 (%2)").arg(shown, lengthText(one.value, unit)), one.name);
  }
  auto* from = new LengthField(QStringLiteral("sawSavingsFrom"), 0.0, 100000.0, unit, Text::tr("From"),
                               Text::tr("The first value tried"));
  auto* to = new LengthField(QStringLiteral("sawSavingsTo"), 0.0, 100000.0, unit, Text::tr("To"),
                             Text::tr("The last value tried"));
  auto* step = new LengthField(QStringLiteral("sawSavingsStep"), 0.001, 10000.0, unit, Text::tr("Step"),
                               Text::tr("The step from a value to the next"));
  form->addRow(Text::tr("Parameter"), parameter);
  form->addRow(Text::tr("From"), from);
  form->addRow(Text::tr("To"), to);
  form->addRow(Text::tr("Step"), step);
  column->addLayout(form);
  auto* searchRow = new QHBoxLayout;
  auto* search = new QPushButton(Text::tr("&Search"));
  search->setObjectName(QStringLiteral("sawSavingsSearch"));
  search->setToolTip(Text::tr("Tries the values, the design unchanged"));
  searchRow->addWidget(search);
  searchRow->addStretch(1);
  column->addLayout(searchRow);
  auto* table = new QTreeWidget;
  table->setObjectName(QStringLiteral("sawSavingsValues"));
  table->setColumnCount(kColumns);
  table->setHeaderLabels({Text::tr("Value"), Text::tr("Sheets"), Text::tr("State")});
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  panel::setCompactIndentation(table, panel::Indent::Flat);
  table->setRootIsDecorated(false);
  column->addWidget(table, 1);
  auto* found = new QLabel(Text::tr("Search lists how many sheets each value takes."));
  found->setObjectName(QStringLiteral("sawSavingsFound"));
  found->setWordWrap(true);
  column->addWidget(found);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("sawSavingsProblem"));
  column->addWidget(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("sawSavingsOk"));
  ok->setText(Text::tr("Use Value"));
  ok->setAutoDefault(false);
  column->addWidget(buttons);

  const auto now = [&] { return parameters.at(std::max(0, parameter->currentIndex())).value; };
  const auto update = [&] {
    QString problem;
    for (const LengthField* field : {from, to, step}) {
      problem = problem.isEmpty() ? field->problem() : problem;
    }
    search->setEnabled(sheetstock::showProblem(wrong, problem));
    const QTreeWidgetItem* item = table->currentItem();
    const bool usable = item != nullptr && item->isSelected() && item->data(kSheets, Qt::UserRole).toInt() > 0 &&
                        std::abs(item->data(kValue, Qt::UserRole).toDouble() - now()) > 1e-9;
    ok->setEnabled(usable);
    ok->setToolTip(usable ? Text::tr("Sets the parameter and lays the plan out again, one undo step")
                          : Text::tr("Choose another value than the design has"));
  };
  const auto clear = [&] {
    table->clear();
    found->setText(Text::tr("Search lists how many sheets each value takes."));
    update();
  };
  const auto range = [&] {
    from->setMillimetres(std::max(0.0, now() - 5.0));
    to->setMillimetres(now() + 5.0);
    clear();
  };
  step->setMillimetres(1.0);
  range();
  QObject::connect(parameter, &QComboBox::currentIndexChanged, &dialog, range);
  for (const LengthField* field : {from, to, step}) {
    QObject::connect(field, &LengthField::lengthChanged, &dialog, clear);
  }
  QObject::connect(table, &QTreeWidget::itemSelectionChanged, &dialog, update);
  QObject::connect(search, &QPushButton::clicked, &dialog, [&] {
    QJsonObject result;
    if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("search_saw_savings")},
                               {QStringLiteral("drawing"), drawing},
                               {QStringLiteral("parameter"), parameter->currentData().toString()},
                               {QStringLiteral("from"), from->length()},
                               {QStringLiteral("to"), to->length()},
                               {QStringLiteral("step"), step->length()}},
                              &result)) {
      if (!host.lastCancelled()) {
        sheetstock::showProblem(wrong, modelMessage(host.lastError()));
      }
      return;
    }
    table->clear();
    QStringList logged;
    int planned = 0;
    for (const QJsonValue& value : result.value(QStringLiteral("values")).toArray()) {
      const QJsonObject row = value.toObject();
      const double length = row.value(QStringLiteral("value")).toDouble();
      const int sheets = row.value(QStringLiteral("sheets")).toInt();
      auto* item = new QTreeWidgetItem(table);
      item->setText(kValue, lengthText(length, unit));
      item->setData(kValue, Qt::UserRole, length);
      item->setData(kSheets, Qt::UserRole, sheets);
      planned += sheets > 0 ? 1 : 0;
      item->setText(kSheets, sheets > 0 ? QString::number(sheets) : QStringLiteral("–"));
      item->setTextAlignment(kValue, Qt::AlignRight | Qt::AlignVCenter);
      item->setTextAlignment(kSheets, Qt::AlignRight | Qt::AlignVCenter);
      const QString problem = modelMessage(userText(row.value(QStringLiteral("problem")).toString()));
      item->setText(kState, !problem.isEmpty()                    ? problem
                            : std::abs(length - now()) < 1e-9 ? Text::tr("The design's value now")
                                                                  : QString());
      item->setToolTip(kState, item->text(kState));
      logged << QStringLiteral("%1: %2").arg(length).arg(sheets);
    }
    QStringList said;
    for (const QJsonValue& value : result.value(QStringLiteral("changes")).toArray()) {
      const QJsonObject change = value.toObject();
      const int before = change.value(QStringLiteral("sheets")).toInt();
      const int after = change.value(QStringLiteral("next_sheets")).toInt();
      if (before > 0 && after > 0) {
        said << Text::tr("%1 takes %2, %3 takes %4.")
                    .arg(lengthText(change.value(QStringLiteral("last")).toDouble(), unit),
                         Text::tr("%n sheet(s)", nullptr, before),
                         lengthText(change.value(QStringLiteral("next")).toDouble(), unit),
                         Text::tr("%n sheet(s)", nullptr, after));
      }
    }
    if (planned < table->topLevelItemCount()) {
      said << Text::tr("Values without a plan: %1. The list says why.").arg(table->topLevelItemCount() - planned);
    }
    found->setText(said.isEmpty() ? Text::tr("The number of sheets is the same at every value.")
                                  : said.join(QLatin1Char('\n')));
    for (int c = 0; c < kColumns; ++c) {
      table->resizeColumnToContents(c);
    }
    update();
    qInfo().noquote() << QStringLiteral("Saw plan savings: %1").arg(logged.join(QStringLiteral(", ")));
  });
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  dialog.resize(520, 620);
  qDebug().noquote() << QStringLiteral("Saw plan Find Savings dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted || table->currentItem() == nullptr) {
    return false;
  }
  const double value = table->currentItem()->data(kValue, Qt::UserRole).toDouble();
  const QString expression = QString::number(value, 'g', 12) + QStringLiteral(" mm");
  QJsonObject last;
  if (!host.runModelCommandsAnswered(
          QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_parameter")},
                                 {QStringLiteral("name"), parameter->currentData().toString()},
                                 {QStringLiteral("expression"), expression}},
                     QJsonObject{{QStringLiteral("cmd"), QStringLiteral("plan_saw_cuts")},
                                 {QStringLiteral("drawing"), drawing}}},
          Text::tr("Use Value of Find Savings"), last)) {
    showRefusal(host);
    return false;
  }
  tellPlan(host, last);
  return true;
}

} // namespace mitcad::saw
