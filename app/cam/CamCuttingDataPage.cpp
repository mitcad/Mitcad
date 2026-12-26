// SPDX-License-Identifier: MIT
#include "CamCuttingDataPage.hpp"

#include "CamUnitTexts.hpp"

#include <QComboBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QMenu>
#include <QPushButton>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include <array>
#include <cmath>
#include <utility>

#include "../framework/Dialogs.hpp"

namespace mitcad {
namespace {

// The table's number columns: the file's key and the column's heading.
struct Column {
  const char* key;
  const char* heading;
  const char* tooltip;
};

const std::array<Column, 9> kColumns{{
    {"carbide_vc", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Carbide end mill\nm/min"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A carbide end mill's cutting speed")},
    {"carbide_fz10", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Chip load\nat 10 mm"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A 10 mm carbide end mill's chip load per tooth (mm); smaller and "
                                             "larger tools are scaled from it")},
    {"hss_vc", QT_TRANSLATE_NOOP("CamCuttingDataPage", "HSS end mill\nm/min"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "An HSS end mill's cutting speed (HSS-Co: 1.15 times)")},
    {"hss_fz10", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Chip load\nat 10 mm"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A 10 mm HSS end mill's chip load per tooth (mm)")},
    {"carbide_drill_vc", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Carbide drill\nm/min"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A carbide drill's cutting speed")},
    {"carbide_drill_f10", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Feed per rev\nat 10 mm"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A 10 mm carbide drill's feed per revolution (mm); other sizes "
                                             "are scaled from it")},
    {"hss_drill_vc", QT_TRANSLATE_NOOP("CamCuttingDataPage", "HSS drill\nm/min"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "An HSS or HSS-Co drill's cutting speed")},
    {"hss_drill_f10", QT_TRANSLATE_NOOP("CamCuttingDataPage", "Feed per rev\nat 10 mm"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "A 10 mm HSS drill's feed per revolution (mm)")},
    {"tap_vc", QT_TRANSLATE_NOOP("CamCuttingDataPage", "HSS tap\nm/min"),
     QT_TRANSLATE_NOOP("CamCuttingDataPage", "An HSS tap's cutting speed (its feed is its pitch)")},
}};

constexpr int kMaterialRole = Qt::UserRole + 1;

QString number(double value) {
  QString text = QString::number(value, 'f', value < 1.0 ? 3 : 1);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

} // namespace

CamCuttingDataPage::CamCuttingDataPage(CamMachinesDialog::Host host, QWidget* parent)
    : QWidget(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("camCuttingDataPage"));
  auto* layout = new QVBoxLayout(this);
  auto* top = new QHBoxLayout;
  auto* listLabel = new QLabel(tr("Materials for:"));
  m_list = new QComboBox;
  m_list->setObjectName(QStringLiteral("camCuttingDataList"));
  m_list->addItem(tr("Milling"), QStringLiteral("mill_materials"));
  m_list->addItem(tr("Router"), QStringLiteral("router_materials"));
  m_list->setToolTip(tr("The materials a mill offers, or a router (a machine whose rigidity is Router)"));
  listLabel->setBuddy(m_list);
  top->addWidget(listLabel);
  top->addWidget(m_list);
  top->addStretch(1);
  m_add = new QPushButton(tr("Add Material…"));
  m_add->setObjectName(QStringLiteral("camCuttingDataAdd"));
  m_add->setAutoDefault(false);
  top->addWidget(m_add);
  layout->addLayout(top);
  QString hintText = tr("Type your shop's numbers over MitCad's (gray). An empty cell uses MitCad's number. "
                        "Shared by every machine; Calculate… uses them.");
  // The table's numbers are entered per 10 mm of diameter, one file for
  // every design: metric in an inch design too, which says so (mitcad#6458).
  if (const QString metric = cam::metricTableText(m_host.lengthUnit); !metric.isEmpty()) {
    hintText += QLatin1Char(' ') + metric;
  }
  auto* hint = new QLabel(hintText);
  hint->setObjectName(QStringLiteral("camCuttingDataHint"));
  hint->setWordWrap(true);
  layout->addWidget(hint);
  m_table = new QTableWidget;
  m_table->setObjectName(QStringLiteral("camCuttingDataTable"));
  m_table->setColumnCount(static_cast<int>(kColumns.size()) + 1);
  QStringList headings{tr("Material")};
  for (const Column& column : kColumns) {
    headings << tr(column.heading);
  }
  m_table->setHorizontalHeaderLabels(headings);
  for (std::size_t i = 0; i < kColumns.size(); ++i) {
    m_table->horizontalHeaderItem(static_cast<int>(i) + 1)->setToolTip(tr(kColumns[i].tooltip));
  }
  m_table->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
  m_table->verticalHeader()->hide();
  m_table->setContextMenuPolicy(Qt::CustomContextMenu);
  layout->addWidget(m_table, 1);
  auto* bottom = new QHBoxLayout;
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("camCuttingDataStatus"));
  m_status->setWordWrap(true);
  bottom->addWidget(m_status, 1);
  m_save = new QPushButton(tr("Save"));
  m_save->setObjectName(QStringLiteral("camCuttingDataSave"));
  m_save->setAutoDefault(false);
  bottom->addWidget(m_save);
  layout->addLayout(bottom);

  connect(m_list, &QComboBox::currentIndexChanged, this, [this] { fill(); });
  connect(m_add, &QPushButton::clicked, this, [this] { addMaterial(); });
  connect(m_save, &QPushButton::clicked, this, [this] { save(); });
  connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem*) {
    if (!m_filling) {
      readTable();
    }
  });
  connect(m_table, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) { rowMenu(at); });
  refresh();
}

QString CamCuttingDataPage::listKey() const { return m_list->currentData().toString(); }

void CamCuttingDataPage::refresh() {
  try {
    m_data = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_cutting_data")}}).toObject();
    m_status->setText(m_data.value(QStringLiteral("folder")).isNull()
                          ? tr("There is no user library folder: the numbers cannot be saved.")
                          : tr("Saved in %1 (version %2)")
                                .arg(m_data.value(QStringLiteral("path")).toString())
                                .arg(m_data.value(QStringLiteral("version")).toInt()));
  } catch (const std::exception& e) {
    m_data = QJsonObject();
    m_status->setText(QString::fromUtf8(e.what()));
    qWarning().noquote() << QStringLiteral("CAM cutting data not read: %1").arg(QString::fromUtf8(e.what()));
  }
  m_shop = m_data.value(QStringLiteral("shop")).toObject();
  m_lists = {{QStringLiteral("mill_materials"), m_data.value(QStringLiteral("mill_materials"))},
             {QStringLiteral("router_materials"), m_data.value(QStringLiteral("router_materials"))}};
  m_changed = false;
  m_save->setEnabled(false);
  const bool saving = !m_data.value(QStringLiteral("folder")).isNull() && !m_data.isEmpty();
  m_table->setEnabled(saving);
  m_add->setEnabled(saving);
  fill();
}

void CamCuttingDataPage::fill() {
  m_filling = true;
  const QJsonArray materials = m_data.value(QStringLiteral("materials")).toArray();
  const QJsonArray list = m_lists.value(listKey()).toArray();
  m_table->setRowCount(static_cast<int>(list.size()));
  int row = 0;
  for (const QJsonValue& value : list) {
    const QString material = value.toString();
    QJsonObject info;
    for (const QJsonValue& m : materials) {
      if (m.toObject().value(QStringLiteral("material")).toString() == material) {
        info = m.toObject();
      }
    }
    auto* name = new QTableWidgetItem(info.value(QStringLiteral("label")).toString(material));
    name->setFlags(name->flags() & ~Qt::ItemIsEditable);
    name->setData(kMaterialRole, material);
    m_table->setItem(row, 0, name);
    const QJsonObject defaults = info.value(QStringLiteral("defaults")).toObject();
    const QJsonObject own = m_shop.value(material).toObject();
    for (std::size_t i = 0; i < kColumns.size(); ++i) {
      const QString key = QString::fromLatin1(kColumns[i].key);
      auto* cell = new QTableWidgetItem;
      QFont font = cell->font();
      if (own.value(key).isDouble()) {
        cell->setText(number(own.value(key).toDouble()));
        font.setBold(true);
      } else {
        const QJsonValue fallback = defaults.value(key);
        cell->setText(fallback.isDouble() ? number(fallback.toDouble()) : QString());
        cell->setForeground(palette().color(QPalette::Disabled, QPalette::Text));
      }
      cell->setFont(font);
      cell->setData(Qt::UserRole, own.value(key).isDouble());
      m_table->setItem(row, static_cast<int>(i) + 1, cell);
    }
    ++row;
  }
  m_filling = false;
}

void CamCuttingDataPage::readTable() {
  // Each cell: a number other than MitCad's is the shop's; empty or MitCad's
  // number again: none of the shop's.
  const QJsonArray materials = m_data.value(QStringLiteral("materials")).toArray();
  for (int row = 0; row < m_table->rowCount(); ++row) {
    const QString material = m_table->item(row, 0)->data(kMaterialRole).toString();
    QJsonObject defaults;
    for (const QJsonValue& m : materials) {
      if (m.toObject().value(QStringLiteral("material")).toString() == material) {
        defaults = m.toObject().value(QStringLiteral("defaults")).toObject();
      }
    }
    QJsonObject own = m_shop.value(material).toObject();
    for (std::size_t i = 0; i < kColumns.size(); ++i) {
      const QString key = QString::fromLatin1(kColumns[i].key);
      const QTableWidgetItem* cell = m_table->item(row, static_cast<int>(i) + 1);
      bool ok = false;
      const double value = cell->text().trimmed().replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
      const QJsonValue fallback = defaults.value(key);
      const bool theirs = fallback.isDouble() && ok && std::abs(value - fallback.toDouble()) < 1e-9 &&
                          !cell->data(Qt::UserRole).toBool();
      if (ok && value > 0.0 && !theirs) {
        own.insert(key, value);
      } else {
        own.remove(key);
      }
    }
    if (own.isEmpty()) {
      m_shop.remove(material);
    } else {
      m_shop.insert(material, own);
    }
  }
  m_changed = true;
  m_save->setEnabled(true);
  fill();
}

void CamCuttingDataPage::addMaterial() {
  const QJsonArray list = m_lists.value(listKey()).toArray();
  QMenu menu(this);
  for (const QJsonValue& m : m_data.value(QStringLiteral("materials")).toArray()) {
    const QString material = m.toObject().value(QStringLiteral("material")).toString();
    if (list.contains(material)) {
      continue;
    }
    QAction* action = menu.addAction(m.toObject().value(QStringLiteral("label")).toString(material));
    connect(action, &QAction::triggered, this, [this, material] {
      QJsonArray now = m_lists.value(listKey()).toArray();
      now.append(material);
      m_lists.insert(listKey(), now);
      qInfo().noquote() << QStringLiteral("CAM cutting data: %1 added to %2").arg(material, listKey());
      m_changed = true;
      m_save->setEnabled(true);
      fill();
    });
  }
  if (menu.isEmpty()) {
    menu.addAction(tr("Every material is on the list"))->setEnabled(false);
  }
  execMenu(&menu, m_add->mapToGlobal(QPoint(0, m_add->height())));
}

void CamCuttingDataPage::rowMenu(const QPoint& at) {
  const QTableWidgetItem* item = m_table->itemAt(at);
  if (item == nullptr) {
    return;
  }
  const QString material = m_table->item(item->row(), 0)->data(kMaterialRole).toString();
  QMenu menu(this);
  QAction* reset = menu.addAction(tr("Reset to MitCad's Numbers"));
  reset->setEnabled(m_shop.contains(material));
  QAction* remove = menu.addAction(tr("Remove from List"));
  remove->setEnabled(m_lists.value(listKey()).toArray().size() > 1);
  QAction* chosen = execMenu(&menu, m_table->viewport()->mapToGlobal(at));
  if (chosen == reset) {
    m_shop.remove(material);
  } else if (chosen == remove) {
    QJsonArray now;
    for (const QJsonValue& m : m_lists.value(listKey()).toArray()) {
      if (m.toString() != material) {
        now.append(m);
      }
    }
    m_lists.insert(listKey(), now);
  } else {
    return;
  }
  m_changed = true;
  m_save->setEnabled(true);
  fill();
}

void CamCuttingDataPage::save() {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_cutting_data_put")},
                      {QStringLiteral("expected_version"), m_data.value(QStringLiteral("version")).toInt()},
                      {QStringLiteral("data"),
                       QJsonObject{{QStringLiteral("mill_materials"), m_lists.value(QStringLiteral("mill_materials"))},
                                   {QStringLiteral("router_materials"),
                                    m_lists.value(QStringLiteral("router_materials"))},
                                   {QStringLiteral("shop"), m_shop}}}};
  QJsonObject result;
  if (!m_host.run(command, &result)) {
    m_status->setText(m_host.lastError());
    qInfo().noquote() << QStringLiteral("CAM cutting data not saved: %1").arg(m_host.lastError());
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM cutting data saved: version %1")
                           .arg(result.value(QStringLiteral("version")).toInt());
  refresh();
}

} // namespace mitcad
