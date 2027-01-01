// SPDX-License-Identifier: MIT
#include "CamCuttingDataPage.hpp"
#include "CuttingGroups.hpp"

#include "CamUnitTexts.hpp"

#include <QFont>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include <array>
#include <exception>
#include <utility>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The table's number columns: the file's key and the column's heading.
struct Column {
  const char* key;
  const char* heading;
  const char* tooltip;
};

const std::array<Column, 9> kColumns{{
    {"carbide_vc", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Carbide end mill\nm/min"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "A carbide end mill's cutting speed")},
    {"carbide_fz10", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Chip load\nat 10 mm"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage",
                       "A 10 mm carbide end mill's chip load per tooth (mm); smaller and larger tools are scaled "
                       "from it")},
    {"hss_vc", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "HSS end mill\nm/min"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage",
                       "An HSS end mill's cutting speed; an HSS-Co one's is 1.15 times it")},
    {"hss_fz10", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Chip load\nat 10 mm"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "A 10 mm HSS end mill's chip load per tooth (mm)")},
    {"carbide_drill_vc", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Carbide drill\nm/min"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "A carbide drill's cutting speed")},
    {"carbide_drill_f10", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Feed per rev\nat 10 mm"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage",
                       "A 10 mm carbide drill's feed per revolution (mm); other sizes are scaled from it")},
    {"hss_drill_vc", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "HSS drill\nm/min"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "An HSS or HSS-Co drill's cutting speed")},
    {"hss_drill_f10", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "Feed per rev\nat 10 mm"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "A 10 mm HSS drill's feed per revolution (mm)")},
    {"tap_vc", QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "HSS tap\nm/min"),
     QT_TRANSLATE_NOOP("mitcad::CamCuttingDataPage", "An HSS tap's cutting speed; its feed is its pitch")},
}};

constexpr int kMaterialRole = Qt::UserRole + 1;
constexpr int kInheritedRole = Qt::UserRole + 2; // the number used without the place's own
constexpr int kPlaceRole = Qt::UserRole + 3;     // where the number shown is from

QString number(double value) {
  QString text = QString::number(value, 'f', value < 1.0 ? 3 : 1);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

// The object with a place's lists: a project without a file of its own
// offers what My library does.
QJsonObject listsOf(const QJsonObject& data) {
  const bool borrowed = data.value(QStringLiteral("library")).toString() == QStringLiteral("project") &&
                        data.value(QStringLiteral("version")).toInt() == 0;
  return borrowed ? data.value(QStringLiteral("used")).toObject() : data;
}

} // namespace

CamCuttingDataPage::CamCuttingDataPage(CamMachinesDialog::Host host, QWidget* parent)
    : QWidget(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("camCuttingDataPage"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  m_hint = new QLabel;
  m_hint->setObjectName(QStringLiteral("camCuttingDataHint"));
  m_hint->setWordWrap(true);
  showHint();
  layout->addWidget(m_hint);
  m_table = new QTableWidget;
  m_table->setObjectName(QStringLiteral("camCuttingDataTable"));
  m_table->setColumnCount(static_cast<int>(kColumns.size()) + 1);
  QStringList headings{tr("Cutting Group")};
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
  // The chosen number and from where it is.
  m_origin = new QLabel;
  m_origin->setObjectName(QStringLiteral("camCuttingDataOrigin"));
  m_origin->setWordWrap(true);
  layout->addWidget(m_origin);
  auto* bottom = new QHBoxLayout;
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("camCuttingDataStatus"));
  m_status->setWordWrap(true);
  bottom->addWidget(m_status, 1);
  m_add = new QPushButton(tr("Add Material…"));
  m_add->setObjectName(QStringLiteral("camCuttingDataAdd"));
  m_add->setAutoDefault(false);
  bottom->addWidget(m_add);
  m_save = new QPushButton(tr("Save"));
  m_save->setObjectName(QStringLiteral("camCuttingDataSave"));
  m_save->setAutoDefault(false);
  bottom->addWidget(m_save);
  layout->addLayout(bottom);

  connect(m_add, &QPushButton::clicked, this, [this] { addMaterial(); });
  connect(m_save, &QPushButton::clicked, this, [this] { save(); });
  connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem*) {
    if (!m_filling) {
      readTable();
    }
  });
  connect(m_table, &QTableWidget::currentItemChanged, this, [this] { showOrigin(); });
  connect(m_table, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) { rowMenu(at); });
}

QVector<LibraryItem> CamCuttingDataPage::items() const {
  QVector<LibraryItem> items;
  const auto add = [&items](const QString& library, const QString& id, const QString& name) {
    LibraryItem item;
    item.kind = QStringLiteral("cutting_data");
    item.library = library;
    item.readOnly = library == QStringLiteral("examples");
    item.place = item.readOnly ? QStringLiteral("mitcad") : library;
    item.id = id;
    item.name = name;
    items.append(item);
  };
  for (const QString& place : writablePlaces(false, !m_host.projectFolder.isEmpty())) {
    add(place, QStringLiteral("mill_materials"), tr("Milling"));
    add(place, QStringLiteral("router_materials"), tr("Router"));
  }
  add(QStringLiteral("examples"), QStringLiteral("all"), tr("MitCad's Numbers"));
  return items;
}

QJsonObject CamCuttingDataPage::readPlace(const QString& library) {
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_cutting_data")},
                    {QStringLiteral("library"), library}};
  if (!m_host.projectFolder.isEmpty()) {
    asked.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  try {
    return m_host.query(asked).toObject();
  } catch (const std::exception& e) {
    const QString why = QString::fromUtf8(e.what());
    m_status->setText(modelMessage(userText(why)));
    qWarning().noquote() << QStringLiteral("CAM cutting data not read: %1").arg(logname::text(why));
    return {};
  }
}

void CamCuttingDataPage::showItem(const LibraryItem& item) {
  if (m_changed && item.library != m_library) {
    const bool kept =
        sheetQuestion(this, tr("Cutting Data"),
                      tr("Save the numbers you changed in %1?").arg(placeName(m_library)),
                      QMessageBox::Yes | QMessageBox::No, QMessageBox::Yes) == QMessageBox::Yes;
    if (kept) {
      save();
    }
    m_changed = false;
  }
  m_listKey = item.id;
  if (m_changed) {
    fill(); // the same file's other list: what was typed stays
    return;
  }
  m_library = item.library;
  read();
}

void CamCuttingDataPage::showHint() {
  // Which numbers these are (mitcad#7215): a material's own are its
  // Machining values in Material Library.
  QString text = m_library == QStringLiteral("project")
                     ? tr("This project's numbers for each cutting group: every material that cuts like it uses them. "
                          "Type them over My library's (italic) and MitCad's (gray). An empty cell uses My library's "
                          "number, else MitCad's. Shared by every machine; Calculate… uses them.")
                     : tr("Your shop's numbers for each cutting group: every material that cuts like it uses them. "
                          "Type them over MitCad's (gray). An empty cell uses MitCad's number. Shared by every "
                          "machine; Calculate… uses them.");
  // The table's numbers are entered per 10 mm of diameter, one file for
  // every design: metric in an inch design too, which says so (mitcad#6458).
  if (const QString metric = cam::metricTableText(m_host.lengthUnit); !metric.isEmpty()) {
    text += QLatin1Char(' ') + metric;
  }
  m_hint->setText(text);
}

void CamCuttingDataPage::read() {
  showHint();
  const bool builtIn = m_library == QStringLiteral("examples");
  m_data = readPlace(builtIn ? QStringLiteral("user") : m_library);
  const bool saving = !builtIn && !m_data.isEmpty() && !m_data.value(QStringLiteral("folder")).isNull();
  const int version = m_data.value(QStringLiteral("version")).toInt();
  if (builtIn) {
    m_status->setText(tr("Used where neither the project nor My library has a number of its own."));
  } else if (!m_data.isEmpty()) {
    m_status->setText(!saving       ? tr("There is no user library folder: the numbers cannot be saved.")
                      : version > 0 ? tr("Saved in %1 (version %2)")
                                          .arg(m_data.value(QStringLiteral("path")).toString())
                                          .arg(version)
                                    : tr("No numbers here yet: type one and Save."));
  }
  if (builtIn) {
    QJsonArray all;
    for (const QJsonValue& m : m_data.value(QStringLiteral("materials")).toArray()) {
      all.append(m.toObject().value(QStringLiteral("material")));
    }
    m_shop = QJsonObject();
    m_lists = {{QStringLiteral("all"), all}};
  } else {
    m_shop = m_data.value(QStringLiteral("shop")).toObject();
    const QJsonObject lists = listsOf(m_data);
    m_lists = {{QStringLiteral("mill_materials"), lists.value(QStringLiteral("mill_materials"))},
               {QStringLiteral("router_materials"), lists.value(QStringLiteral("router_materials"))}};
  }
  m_changed = false;
  m_save->setEnabled(false);
  m_save->setVisible(!builtIn);
  m_add->setVisible(!builtIn);
  m_table->setEnabled(saving || builtIn);
  m_table->setEditTriggers(builtIn ? QAbstractItemView::NoEditTriggers
                                   : QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                                         QAbstractItemView::AnyKeyPressed);
  m_add->setEnabled(saving);
  fill();
}

QJsonValue CamCuttingDataPage::inherited(const QString& material, const QString& key, QString* place) const {
  const QJsonObject used = m_data.value(QStringLiteral("used")).toObject();
  // The project's table: My library's number where it has one.
  if (m_library == QStringLiteral("project") &&
      used.value(QStringLiteral("from")).toObject().value(material).toObject().value(key).toString() ==
          QStringLiteral("user")) {
    *place = QStringLiteral("user");
    return used.value(QStringLiteral("shop")).toObject().value(material).toObject().value(key);
  }
  *place = QStringLiteral("mitcad");
  for (const QJsonValue& m : m_data.value(QStringLiteral("materials")).toArray()) {
    if (m.toObject().value(QStringLiteral("material")).toString() == material) {
      return m.toObject().value(QStringLiteral("defaults")).toObject().value(key);
    }
  }
  return QJsonValue();
}

void CamCuttingDataPage::fill() {
  m_filling = true;
  const int keptRow = m_table->currentRow();
  const int keptColumn = m_table->currentColumn();
  const QJsonArray list = m_lists.value(m_listKey).toArray();
  m_table->setRowCount(static_cast<int>(list.size()));
  int own = 0;
  int fromUser = 0;
  int row = 0;
  for (const QJsonValue& value : list) {
    const QString material = value.toString();
    auto* name = new QTableWidgetItem(cam::cuttingGroupName(material));
    name->setFlags(name->flags() & ~Qt::ItemIsEditable);
    name->setData(kMaterialRole, material);
    m_table->setItem(row, 0, name);
    const QJsonObject numbers = m_shop.value(material).toObject();
    for (std::size_t i = 0; i < kColumns.size(); ++i) {
      const QString key = QString::fromLatin1(kColumns[i].key);
      QString place;
      const QJsonValue below = inherited(material, key, &place);
      const bool mine = numbers.value(key).isDouble();
      auto* cell = new QTableWidgetItem;
      QFont font = cell->font();
      if (mine) {
        place = m_library;
        cell->setText(number(numbers.value(key).toDouble()));
        font.setBold(true);
        ++own;
      } else {
        cell->setText(below.isDouble() ? number(below.toDouble()) : QString());
        cell->setForeground(themeColor(ColorRole::TextSecondary, palette())); // quiet, not disabled
        if (place == QStringLiteral("user")) {
          font.setItalic(true);
          ++fromUser;
        }
      }
      cell->setFont(font);
      cell->setData(Qt::UserRole, mine);
      cell->setData(kInheritedRole, below.isDouble() ? QVariant(below.toDouble()) : QVariant());
      cell->setData(kPlaceRole, place);
      cell->setToolTip(cell->text().isEmpty()              ? tr("No number")
                       : place == QStringLiteral("mitcad") ? tr("MitCad's number")
                                                           : tr("From %1").arg(placeName(place)));
      m_table->setItem(row, static_cast<int>(i) + 1, cell);
    }
    ++row;
  }
  if (keptRow >= 0 && keptRow < m_table->rowCount()) {
    m_table->setCurrentCell(keptRow, keptColumn);
  }
  m_filling = false;
  showOrigin();
  qInfo().noquote() << QStringLiteral("CAM cutting data shown: %1 %2, %3 materials, %4 of its own, %5 from user")
                           .arg(m_library, m_listKey)
                           .arg(m_table->rowCount())
                           .arg(own)
                           .arg(fromUser);
}

void CamCuttingDataPage::showOrigin() {
  if (m_filling) {
    return;
  }
  const QTableWidgetItem* cell = m_table->currentItem();
  if (cell == nullptr || cell->column() == 0 || cell->text().isEmpty()) {
    m_origin->setText(m_library == QStringLiteral("project")
                          ? tr("Bold: this project's numbers. Italic: My library's. Gray: MitCad's.")
                      : m_library == QStringLiteral("user") ? tr("Bold: your numbers. Gray: MitCad's.")
                                                            : QString());
    return;
  }
  const QString place = cell->data(kPlaceRole).toString();
  const QString what = m_table->item(cell->row(), 0)->text();
  const QString column = tr(kColumns.at(static_cast<std::size_t>(cell->column() - 1)).tooltip);
  m_origin->setText(place == QStringLiteral("mitcad")
                        ? tr("%1: MitCad's number %2. %3.").arg(what, cell->text(), column)
                        : tr("%1: %2, from %3. %4.").arg(what, cell->text(), placeName(place), column));
}

void CamCuttingDataPage::edited() {
  m_changed = true;
  m_save->setEnabled(true);
  fill();
}

void CamCuttingDataPage::readTable() {
  // Each cell: a number other than the one it would use is the place's own;
  // empty, or that number again: none of its own.
  for (int row = 0; row < m_table->rowCount(); ++row) {
    const QString material = m_table->item(row, 0)->data(kMaterialRole).toString();
    QJsonObject own = m_shop.value(material).toObject();
    for (std::size_t i = 0; i < kColumns.size(); ++i) {
      const QString key = QString::fromLatin1(kColumns[i].key);
      const QTableWidgetItem* cell = m_table->item(row, static_cast<int>(i) + 1);
      bool ok = false;
      const double value = cell->text().trimmed().replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
      const QVariant below = cell->data(kInheritedRole);
      // As shown: a number MitCad has in more digits than the cell shows
      // is left as it is.
      const bool untouched = below.isValid() && ok && !cell->data(Qt::UserRole).toBool() &&
                             cell->text().trimmed() == number(below.toDouble());
      if (ok && value > 0.0 && !untouched) {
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
  edited();
}

void CamCuttingDataPage::addMaterial() {
  const QJsonArray list = m_lists.value(m_listKey).toArray();
  QMenu menu(this);
  for (const QJsonValue& m : m_data.value(QStringLiteral("materials")).toArray()) {
    const QString material = m.toObject().value(QStringLiteral("material")).toString();
    if (list.contains(material)) {
      continue;
    }
    QAction* action = menu.addAction(cam::cuttingGroupName(material));
    connect(action, &QAction::triggered, this, [this, material] {
      QJsonArray now = m_lists.value(m_listKey).toArray();
      now.append(material);
      m_lists.insert(m_listKey, now);
      qInfo().noquote() << QStringLiteral("CAM cutting data: %1 added to %2").arg(material, m_listKey);
      edited();
    });
  }
  if (menu.isEmpty()) {
    menu.addAction(tr("Every material is on the list"))->setEnabled(false);
  }
  execMenu(&menu, m_add->mapToGlobal(QPoint(0, m_add->height())));
}

void CamCuttingDataPage::rowMenu(const QPoint& at) {
  const QTableWidgetItem* item = m_table->itemAt(at);
  if (item == nullptr || m_library == QStringLiteral("examples")) {
    return;
  }
  const QString material = m_table->item(item->row(), 0)->data(kMaterialRole).toString();
  QMenu menu(this);
  QAction* reset = menu.addAction(m_library == QStringLiteral("project") ? tr("Reset to My Library's Numbers")
                                                                         : tr("Reset to MitCad's Numbers"));
  reset->setEnabled(m_shop.contains(material));
  QAction* remove = menu.addAction(tr("Remove from List"));
  remove->setEnabled(m_lists.value(m_listKey).toArray().size() > 1);
  QAction* chosen = execMenu(&menu, m_table->viewport()->mapToGlobal(at));
  if (chosen == reset) {
    m_shop.remove(material);
  } else if (chosen == remove) {
    QJsonArray now;
    for (const QJsonValue& m : m_lists.value(m_listKey).toArray()) {
      if (m.toString() != material) {
        now.append(m);
      }
    }
    m_lists.insert(m_listKey, now);
  } else {
    return;
  }
  edited();
}

bool CamCuttingDataPage::save() {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_cutting_data_put")},
                      {QStringLiteral("library"), m_library},
                      {QStringLiteral("expected_version"), m_data.value(QStringLiteral("version")).toInt()},
                      {QStringLiteral("data"),
                       QJsonObject{{QStringLiteral("mill_materials"), m_lists.value(QStringLiteral("mill_materials"))},
                                   {QStringLiteral("router_materials"),
                                    m_lists.value(QStringLiteral("router_materials"))},
                                   {QStringLiteral("shop"), m_shop}}}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  QJsonObject result;
  if (!m_host.run(command, &result)) {
    m_status->setText(modelMessage(userText(m_host.lastError())));
    qInfo().noquote() << QStringLiteral("CAM cutting data not saved: %1").arg(logname::text(m_host.lastError()));
    return false;
  }
  qInfo().noquote() << QStringLiteral("CAM cutting data saved: version %1, %2")
                           .arg(result.value(QStringLiteral("version")).toInt())
                           .arg(m_library);
  read();
  return true;
}

bool CamCuttingDataPage::copyTo(const LibraryItem& item, const QString& place) {
  const QJsonObject from = readPlace(item.library);
  const QJsonObject there = readPlace(place);
  if (from.isEmpty() || there.isEmpty()) {
    return false;
  }
  const int version = there.value(QStringLiteral("version")).toInt();
  const QJsonArray list = listsOf(from).value(item.id).toArray();
  if (version > 0 &&
      sheetQuestion(this, tr("Cutting Data"),
                    tr("%1 has cutting data already. Replace its %2 list and the numbers of the materials on it?")
                        .arg(placeName(place), item.name)) != QMessageBox::Yes) {
    return false;
  }
  // The other list, and the numbers of materials not on this one, stay.
  QJsonObject shop = there.value(QStringLiteral("shop")).toObject();
  const QJsonObject numbers = from.value(QStringLiteral("shop")).toObject();
  for (const QJsonValue& value : list) {
    const QString material = value.toString();
    if (numbers.contains(material)) {
      shop.insert(material, numbers.value(material));
    } else {
      shop.remove(material);
    }
  }
  const QJsonObject lists = listsOf(there);
  QJsonObject data{{QStringLiteral("mill_materials"), lists.value(QStringLiteral("mill_materials"))},
                   {QStringLiteral("router_materials"), lists.value(QStringLiteral("router_materials"))},
                   {QStringLiteral("shop"), shop}};
  data.insert(item.id, list);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_cutting_data_put")},
                      {QStringLiteral("library"), place},
                      {QStringLiteral("expected_version"), version},
                      {QStringLiteral("data"), data}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  if (!m_host.run(command, nullptr)) {
    m_status->setText(modelMessage(userText(m_host.lastError())));
    qInfo().noquote() << QStringLiteral("CAM cutting data not saved: %1").arg(logname::text(m_host.lastError()));
    return false;
  }
  qInfo().noquote() << QStringLiteral("CAM cutting data copied: %1 of %2 to %3").arg(item.id, item.library, place);
  return true;
}

} // namespace mitcad
