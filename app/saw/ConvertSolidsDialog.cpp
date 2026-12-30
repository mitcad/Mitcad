// SPDX-License-Identifier: MIT
// Convert Solids to Sheet Parts… (Make › Saw and Laser,
// app/command-notes/saw-plan.md).
#include "SawTools.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <map>
#include <vector>

#include <QDialog>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QSignalBlocker>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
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

enum Column { kName, kComponent, kSize, kThickness, kQuantity, kState, kColumns };
constexpr int kBodyRole = Qt::UserRole;
constexpr int kOfferedRole = Qt::UserRole + 1;

// The groups under the plates', in this order.
enum class Rest { Uncertain, Already, Not };

QString stateWords(const QJsonObject& row) {
  const QString locked = row.value(QStringLiteral("locked")).toString();
  if (!locked.isEmpty()) {
    return modelMessage(userText(locked));
  }
  const QString reason = row.value(QStringLiteral("reason")).toString();
  if (!reason.isEmpty()) {
    return modelMessage(userText(reason));
  }
  return row.value(QStringLiteral("imported")).toBool() ? Text::tr("Plate of an imported body") : Text::tr("Plate");
}

// The bodies under an item, or its own.
QStringList bodiesOf(const QTreeWidgetItem* item) {
  if (item == nullptr) {
    return {};
  }
  const QString own = item->data(kName, kBodyRole).toString();
  if (!own.isEmpty()) {
    return {own};
  }
  QStringList bodies;
  for (int i = 0; i < item->childCount(); ++i) {
    bodies << bodiesOf(item->child(i));
  }
  return bodies;
}

} // namespace

bool convertSolids(QWidget* parent, DocumentHost& host, const QStringList& selected, const HoverBodies& hover) {
  const QString unit = host.model().lengthUnit();
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("convertSolidsDialog"));
  dialog.setWindowTitle(Text::tr("Convert Solids to Sheet Parts"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(Text::tr("A plate is a solid between two flat parallel faces, with straight edges and "
                                    "holes only straight through. A repeated component is converted once."));
  about->setWordWrap(true);
  column->addWidget(about);

  auto* form = new QFormLayout;
  auto* thinnest = new LengthField(QStringLiteral("convertSolidsThinnest"), 0.01, 1000.0, unit,
                                   Text::tr("Thinnest plate"), Text::tr("Solids thinner than this are no plates"));
  auto* thickest = new LengthField(QStringLiteral("convertSolidsThickest"), 0.01, 1000.0, unit,
                                   Text::tr("Thickest plate"), Text::tr("Solids thicker than this are no plates"));
  thinnest->setMillimetres(1.0);
  thickest->setMillimetres(50.0);
  auto* ratio = new QDoubleSpinBox;
  ratio->setObjectName(QStringLiteral("convertSolidsRatio"));
  ratio->setRange(1.0, 1000.0);
  ratio->setDecimals(1);
  ratio->setValue(3.0);
  ratio->setToolTip(Text::tr("A plate's shorter side is at least this many times its thickness: a bar is no plate"));
  form->addRow(Text::tr("Thinnest plate"), thinnest);
  form->addRow(Text::tr("Thickest plate"), thickest);
  form->addRow(Text::tr("Least width in thicknesses"), ratio);
  column->addLayout(form);

  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("convertSolidsList"));
  tree->setColumnCount(kColumns);
  tree->setHeaderLabels({Text::tr("Solid"), Text::tr("Component"), Text::tr("Size"), Text::tr("Thickness"),
                         Text::tr("Quantity"), Text::tr("State")});
  tree->setSelectionMode(QAbstractItemView::ExtendedSelection);
  tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  column->addWidget(tree, 1);
  auto* none = new QLabel(Text::tr("The design has no solids. Model or insert the plates first."));
  none->setObjectName(QStringLiteral("convertSolidsNone"));
  none->setWordWrap(true);
  column->addWidget(none);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("convertSolidsProblem"));
  column->addWidget(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("convertSolidsOk"));
  ok->setText(Text::tr("Convert"));
  column->addWidget(buttons);

  const auto limits = [&] {
    return QJsonObject{{QStringLiteral("min_thickness"), thinnest->length()},
                       {QStringLiteral("max_thickness"), thickest->length()},
                       {QStringLiteral("min_width_ratio"), ratio->value()}};
  };
  const auto chosen = [tree] {
    QJsonArray bodies;
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      if ((*it)->data(kName, kOfferedRole).toBool() && (*it)->checkState(kName) == Qt::Checked) {
        bodies.append((*it)->data(kName, kBodyRole).toString());
      }
    }
    return bodies;
  };
  const auto update = [&] {
    const qsizetype count = chosen().size();
    const bool right = !wrong->isVisibleTo(&dialog);
    ok->setEnabled(right && count > 0);
    ok->setToolTip(count > 0 ? Text::tr("Converts the checked solids, one undo step")
                             : Text::tr("Check the plates to convert"));
  };
  // The checks made by hand stay when the limits change.
  std::map<QString, bool> byHand;
  const auto fill = [&] {
    const QString first = thinnest->problem();
    if (!sheetstock::showProblem(wrong, first.isEmpty() ? thickest->problem() : first)) {
      update();
      return;
    }
    QJsonObject answer;
    try {
      answer = host.model().queryObject({{QStringLiteral("query"), QStringLiteral("detect_sheet_parts")},
                                         {QStringLiteral("limits"), limits()}});
    } catch (const std::exception& e) {
      sheetstock::showProblem(wrong, modelMessage(QString::fromUtf8(e.what())));
      update();
      return;
    }
    const QJsonArray rows = answer.value(QStringLiteral("rows")).toArray();
    bool anySelected = false;
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      anySelected = anySelected || (row.value(QStringLiteral("convertible")).toBool() &&
                                    selected.contains(row.value(QStringLiteral("body")).toString()));
    }
    const QSignalBlocker quiet(tree);
    tree->clear();
    // The plates by thickness and material, then the rest.
    std::map<std::pair<double, QString>, QList<QJsonObject>> plates;
    std::map<Rest, QList<QJsonObject>> rest;
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      const QString state = row.value(QStringLiteral("state")).toString();
      if (state == QStringLiteral("plate")) {
        const double thickness = std::round(row.value(QStringLiteral("thickness")).toDouble() * 1000.0) / 1000.0;
        plates[{thickness, row.value(QStringLiteral("material")).toString()}].append(row);
      } else {
        rest[state == QStringLiteral("uncertain")    ? Rest::Uncertain
             : state == QStringLiteral("sheet_part") ? Rest::Already
                                                     : Rest::Not]
            .append(row);
      }
    }
    int offered = 0;
    const auto add = [&](const QString& title, const QList<QJsonObject>& members, bool open) {
      auto* group = new QTreeWidgetItem(tree);
      group->setText(kName, QStringLiteral("%1 (%2)").arg(title).arg(members.size()));
      group->setFirstColumnSpanned(true);
      bool any = false;
      for (const QJsonObject& row : members) {
        const QString body = row.value(QStringLiteral("body")).toString();
        const bool convertible = row.value(QStringLiteral("convertible")).toBool();
        auto* item = new QTreeWidgetItem(group);
        item->setText(kName, row.value(QStringLiteral("name")).toString());
        item->setText(kComponent, row.value(QStringLiteral("component_name")).toString());
        if (row.value(QStringLiteral("width")).isDouble()) {
          const double one = row.value(QStringLiteral("width")).toDouble();
          const double other = row.value(QStringLiteral("height")).toDouble();
          item->setText(kSize, sizeText(std::max(one, other), std::min(one, other), unit));
        }
        if (row.value(QStringLiteral("thickness")).isDouble()) {
          item->setText(kThickness, lengthText(row.value(QStringLiteral("thickness")).toDouble(), unit));
        }
        item->setText(kQuantity, QString::number(row.value(QStringLiteral("quantity")).toInt()));
        item->setTextAlignment(kThickness, Qt::AlignRight | Qt::AlignVCenter);
        item->setTextAlignment(kQuantity, Qt::AlignRight | Qt::AlignVCenter);
        const QString state = row.value(QStringLiteral("state")).toString() == QStringLiteral("sheet_part")
                                  ? Text::tr("Sheet part")
                                  : stateWords(row);
        item->setText(kState, state);
        item->setToolTip(kState, state);
        item->setData(kName, kBodyRole, body);
        item->setData(kName, kOfferedRole, convertible);
        if (convertible) {
          item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
          const auto hand = byHand.find(body);
          const bool on = hand != byHand.end() ? hand->second
                          : anySelected        ? selected.contains(body)
                                               : row.value(QStringLiteral("proposed")).toBool();
          item->setCheckState(kName, on ? Qt::Checked : Qt::Unchecked);
          any = true;
          ++offered;
        } else {
          item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        }
      }
      group->setFlags(any ? Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable | Qt::ItemIsAutoTristate
                          : Qt::ItemIsEnabled | Qt::ItemIsSelectable);
      group->setExpanded(open);
    };
    for (const auto& [key, members] : plates) {
      add(groupText(key.second, key.first, unit), members, true);
    }
    for (const auto& [kind, members] : rest) {
      add(kind == Rest::Uncertain ? Text::tr("Uncertain")
          : kind == Rest::Already ? Text::tr("Sheet parts already")
                                  : Text::tr("Not plates"),
          members, kind == Rest::Uncertain);
    }
    tree->setVisible(!rows.isEmpty());
    none->setVisible(rows.isEmpty());
    for (int c = 0; c < kColumns; ++c) {
      tree->resizeColumnToContents(c);
    }
    update();
    qDebug().noquote() << QStringLiteral("Convert Solids lists %1 solid(s): %2 convertible, %3 checked")
                              .arg(rows.size())
                              .arg(offered)
                              .arg(chosen().size());
  };
  QObject::connect(tree, &QTreeWidget::itemChanged, &dialog, [&](QTreeWidgetItem* item, int) {
    if (item->data(kName, kOfferedRole).toBool()) {
      byHand[item->data(kName, kBodyRole).toString()] = item->checkState(kName) == Qt::Checked;
    }
    update();
  });
  QObject::connect(tree, &QTreeWidget::itemSelectionChanged, &dialog, [&] {
    QStringList bodies;
    for (const QTreeWidgetItem* item : tree->selectedItems()) {
      bodies << bodiesOf(item);
    }
    bodies.removeDuplicates();
    if (hover) {
      hover(bodies);
    }
  });
  QObject::connect(thinnest, &LengthField::lengthChanged, &dialog, fill);
  QObject::connect(thickest, &LengthField::lengthChanged, &dialog, fill);
  QObject::connect(ratio, &QDoubleSpinBox::valueChanged, &dialog, fill);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  fill();
  dialog.resize(820, 620);
  qDebug().noquote() << QStringLiteral("Convert Solids to Sheet Parts dialog opened");
  const bool accepted = execDialog(&dialog) == QDialog::Accepted;
  if (hover) {
    hover({});
  }
  if (!accepted) {
    return false;
  }
  QJsonObject result;
  if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("convert_sheet_parts")},
                             {QStringLiteral("bodies"), chosen()},
                             {QStringLiteral("limits"), limits()}},
                            &result)) {
    showRefusal(host);
    return false;
  }
  const int converted = static_cast<int>(result.value(QStringLiteral("converted")).toArray().size());
  const QJsonArray failed = result.value(QStringLiteral("failed")).toArray();
  qInfo().noquote()
      << QStringLiteral("Converted solids to sheet parts: %1, %2 failed").arg(converted).arg(failed.size());
  QString said = Text::tr("Solids converted to sheet parts: %1.").arg(converted);
  for (const QJsonValue& value : failed) {
    const QJsonObject row = value.toObject();
    said += QLatin1Char(' ') + Text::tr("%1 was not converted: %2.")
                                   .arg(row.value(QStringLiteral("name")).toString(),
                                        modelMessage(userText(row.value(QStringLiteral("reason")).toString())));
  }
  host.showStatus(said, failed.isEmpty() ? NoticeLevel::Success : NoticeLevel::Warning);
  return converted > 0;
}

} // namespace mitcad::saw
