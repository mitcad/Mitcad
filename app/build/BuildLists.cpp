// SPDX-License-Identifier: MIT
#include "BuildLists.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <iterator>
#include <limits>
#include <memory>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QCheckBox>
#include <QComboBox>
#include <QDate>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFontMetrics>
#include <QFormLayout>
#include <QFrame>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QHelpEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPair>
#include <QPrinter>
#include <QPushButton>
#include <QShortcut>
#include <QSignalBlocker>
#include <QStandardPaths>
#include <QSettings>
#include <QSaveFile>
#include <QStyle>
#include <QStyleOptionHeader>
#include <QTabWidget>
#include <QTableWidget>
#include <QTimer>
#include <QToolTip>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "BuildModel.hpp"
#include "CutListTables.hpp"
#include "OrderList.hpp"
#include "OrderListDialog.hpp"
#include "PurchasedItemDialog.hpp"
#include "PurchasedItems.hpp"
#include "../library/PartOptions.hpp"
#include "../library/SupplierShops.hpp"
#include "../printing/PaperPrint.hpp"

#include "../platform/MacDialogs.hpp"
#include "../framework/InputTurn.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::build {
namespace {

// The parts list's property columns as last typed (mitcad#496), for the
// next time the list opens in this session.
QString& lastPropertyColumns() {
  static QString columns;
  return columns;
}

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// For the log lines, which keep the model's metric units: a mass in
// kilograms; running metres, three decimals; a volume in m³, four; a
// covered area in m², three (mitcad#477). The tables show them in the
// design's units (CutListTables.hpp, mitcad#4287).
QString massText(const QJsonValue& mass) {
  return mass.isDouble() ? QString::number(mass.toDouble(), 'f', 3) : QString();
}
QString metresText(const QJsonValue& metres) {
  return metres.isDouble() ? QString::number(metres.toDouble(), 'f', 3) : QString();
}
QString volumeText(const QJsonValue& volume) {
  return volume.isDouble() ? QString::number(volume.toDouble(), 'f', 4) : QString();
}
QString areaText(const QJsonValue& area) {
  return area.isDouble() ? QString::number(area.toDouble(), 'f', 3) : QString();
}

QString countText(const QJsonValue& value) {
  if (value.isDouble()) {
    return QString::number(value.toInt());
  }
  if (value.isArray()) {
    return QString::number(value.toArray().size());
  }
  return value.toString();
}

// The table's columns and rows; `fit` sizes the columns to them (not when
// the Bill of Materials is only sorted or filtered again, mitcad#4627).
void fill(QTableWidget* table, const ListTable& list, bool fit = true) {
  table->clear();
  table->setColumnCount(static_cast<int>(list.columns.size()));
  table->setHorizontalHeaderLabels(list.columns);
  table->setRowCount(static_cast<int>(list.rows.size()));
  for (int r = 0; r < list.rows.size(); ++r) {
    const QStringList& cells = list.rows[r];
    for (int c = 0; c < cells.size() && c < list.columns.size(); ++c) {
      auto* item = new QTableWidgetItem(cells[c]);
      item->setToolTip(list.tooltips.value(r));
      table->setItem(r, c, item);
    }
  }
  if (fit) {
    table->resizeColumnsToContents();
  }
}

// A list's table; with `header`, that header (the Bill of Materials',
// mitcad#4627) in place of the table's own.
QTableWidget* newTable(const QString& name, QHeaderView* header = nullptr) {
  auto* table = new QTableWidget;
  if (header != nullptr) {
    table->setHorizontalHeader(header);
  }
  table->setObjectName(name);
  table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  table->setSelectionBehavior(QAbstractItemView::SelectRows);
  table->horizontalHeader()->setStretchLastSection(true);
  table->verticalHeader()->setVisible(false);
  mac::styleListTable(table);
  return table;
}

// The lines of a list's text (CRLF ends, mitcad#1641), blank ones left out,
// for the log.
QStringList logLines(const QString& text) {
  return text.split(QStringLiteral("\r\n"), Qt::SkipEmptyParts);
}

// The Bill of Materials' column filter field (mitcad#5646) is a frame in
// the window itself, over its table: Enter, Return and Esc in the field
// close it and do not reach the window (its default button, its Esc that
// closes it); a press anywhere outside the frame closes it as a popup
// closes, and so does a resize of the window it sits in. Watches the field
// always and the application (installed by openFilter) while it is open.
class FilterCloser : public QObject {
public:
  FilterCloser(QFrame* frame, QLineEdit* field, std::function<void()> close)
      : QObject(frame), m_frame(frame), m_field(field), m_close(std::move(close)) {
    m_field->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::ShortcutOverride:
    case QEvent::KeyPress:
      if (watched == m_field) {
        const int key = static_cast<QKeyEvent*>(event)->key();
        if (key == Qt::Key_Return || key == Qt::Key_Enter || key == Qt::Key_Escape) {
          // Taken by the field: the override keeps the key from the
          // window's shortcuts, the press closes the field.
          event->accept();
          if (event->type() == QEvent::KeyPress) {
            m_close();
          }
          return true;
        }
      }
      break;
    case QEvent::MouseButtonPress:
    case QEvent::MouseButtonDblClick:
      if (m_frame->isVisible()) {
        const auto* widget = qobject_cast<const QWidget*>(watched);
        if (widget != nullptr && widget != m_frame && !m_frame->isAncestorOf(widget)) {
          m_close();
        }
      }
      break;
    case QEvent::Resize:
      if (m_frame->isVisible() && watched == m_frame->parentWidget()) {
        m_close();
      }
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QFrame* m_frame;
  QLineEdit* m_field;
  std::function<void()> m_close;
};

} // namespace

// The cut list's Kerf field (mitcad#4287): its value in the design's unit,
// shown with the unit; a typed plain number is in that unit, a number with
// a length unit (`3 mm`) in its own.
class KerfSpinBox : public QDoubleSpinBox {
public:
  // The unit, its range (0 to 20 mm), decimals (mm 1 as before; another
  // unit one more than the lists show) and step (0.5 mm). The value is
  // set after.
  void setUnit(const QString& unit) {
    m_unit = unit;
    const double size = lengthUnitSize(unit);
    const int decimals = millimetreUnit(unit) ? 1 : listLengthDecimals(unit) + 1;
    setDecimals(decimals);
    setRange(0.0, 20.0 / size);
    setSingleStep(millimetreUnit(unit) ? 0.5 : std::round(0.5 / size * std::pow(10.0, decimals)) /
                                                   std::pow(10.0, decimals));
  }

  QValidator::State validate(QString& input, int& /*pos*/) const override {
    const std::optional<double> millimetres = kerfMillimetres(input, m_unit);
    if (!millimetres) {
      return QValidator::Intermediate;
    }
    const double value = *millimetres / lengthUnitSize(m_unit);
    return value >= minimum() && value <= maximum() ? QValidator::Acceptable : QValidator::Intermediate;
  }

  double valueFromText(const QString& text) const override {
    const std::optional<double> millimetres = kerfMillimetres(text, m_unit);
    return millimetres ? *millimetres / lengthUnitSize(m_unit) : value();
  }

  QString textFromValue(double value) const override {
    return QString::number(value, 'f', decimals()) + QLatin1Char(' ') + m_unit;
  }

  void fixup(QString& input) const override { input = textFromValue(value()); }

private:
  QString m_unit = QStringLiteral("mm");
};

// The Bill of Materials' header (mitcad#4627): a click on a column's name
// sorts by it (the dialog keeps the state and sets the sort indicator),
// the filter button at the column's right end opens its quick filter; the
// button of a filtered column is highlighted, and its tooltip says the
// filter.
class BomHeader : public QHeaderView {
public:
  explicit BomHeader(QWidget* parent = nullptr) : QHeaderView(Qt::Horizontal, parent) {
    setSectionsClickable(true);
    setHighlightSections(false);
  }

  std::function<void(int)> onFilter;
  // A filter button's tooltip.
  std::function<QString(int)> filterTip;

  void setFiltered(const QVector<bool>& filtered) {
    m_filtered = filtered;
    viewport()->update();
  }

  // The filter button of a column, in the viewport's coordinates; empty
  // while the column is too narrow for it.
  QRect filterRect(int section) const {
    const int width = sectionSize(section);
    if (section < 0 || isSectionHidden(section) || width < 2 * kStrip) {
      return {};
    }
    const int right = sectionViewportPosition(section) + width;
    return QRect(right - kStrip + kMargin, (viewport()->height() - kButton) / 2, kButton, kButton);
  }

protected:
  void paintSection(QPainter* painter, const QRect& rect, int logicalIndex) const override {
    if (!rect.isValid()) {
      return;
    }
    if (rect.width() < 2 * kStrip) {
      QHeaderView::paintSection(painter, rect, logicalIndex);
      return;
    }
    // The name and the sort indicator left of the button's strip.
    const QRect label = rect.adjusted(0, 0, -kStrip, 0);
    painter->save();
    QHeaderView::paintSection(painter, label, logicalIndex);
    painter->restore();
    // The strip: the section's own background, without a name.
    QStyleOptionHeader option;
    initStyleOption(&option);
    initStyleOptionForIndex(&option, logicalIndex);
    option.rect = rect;
    option.text.clear();
    option.icon = QIcon();
    option.sortIndicator = QStyleOptionHeader::None;
    painter->save();
    painter->setClipRect(QRect(label.right(), rect.top(), rect.right() - label.right() + 1, rect.height()));
    style()->drawControl(QStyle::CE_HeaderSection, &option, painter, this);
    painter->restore();
    // The button: highlighted while its column is filtered.
    const QRect button(rect.right() + 1 - kStrip + kMargin, rect.top() + (rect.height() - kButton) / 2, kButton,
                       kButton);
    if (m_filtered.value(logicalIndex)) {
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      QColor tint = palette().color(QPalette::Highlight);
      tint.setAlphaF(0.3f);
      painter->setPen(Qt::NoPen);
      painter->setBrush(tint);
      painter->drawRoundedRect(QRectF(button), 3.0, 3.0);
      painter->restore();
    }
    themeIcon(QStringLiteral("filter")).paint(painter, button.adjusted(2, 2, -2, -2), Qt::AlignCenter);
  }

  // The name, the filter button's strip, and the sort indicator's room in
  // the sorted column only: Qt keeps that room in every column while the
  // indicator is shown, which made the list wider than its window.
  QSize sectionSizeFromContents(int logicalIndex) const override {
    QSize size = QHeaderView::sectionSizeFromContents(logicalIndex);
    if (isSortIndicatorShown() && logicalIndex != sortIndicatorSection() && model() != nullptr) {
      QStyleOptionHeader option;
      initStyleOption(&option);
      option.section = logicalIndex;
      option.text = model()->headerData(logicalIndex, orientation(), Qt::DisplayRole).toString();
      QFont bold = font();
      bold.setBold(true);
      option.fontMetrics = QFontMetrics(bold);
      option.sortIndicator = QStyleOptionHeader::None;
      const int plain = style()->sizeFromContents(QStyle::CT_HeaderSection, &option, QSize(), this).width();
      option.sortIndicator = QStyleOptionHeader::SortDown;
      const int sorted = style()->sizeFromContents(QStyle::CT_HeaderSection, &option, QSize(), this).width();
      size.rwidth() -= std::max(0, sorted - plain);
    }
    size.rwidth() += kStrip;
    return size;
  }

  void mousePressEvent(QMouseEvent* event) override {
    m_pressedFilter = filterAt(event->position().toPoint());
    if (m_pressedFilter >= 0 && event->button() == Qt::LeftButton) {
      event->accept();
      return;
    }
    m_pressedFilter = -1;
    QHeaderView::mousePressEvent(event);
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    // A second click on the button is a click of its own.
    if (filterAt(event->position().toPoint()) >= 0) {
      mousePressEvent(event);
      return;
    }
    QHeaderView::mouseDoubleClickEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (m_pressedFilter >= 0) {
      const int section = m_pressedFilter;
      m_pressedFilter = -1;
      event->accept();
      if (filterAt(event->position().toPoint()) == section && onFilter) {
        onFilter(section);
      }
      return;
    }
    QHeaderView::mouseReleaseEvent(event);
  }

  bool viewportEvent(QEvent* event) override {
    if (event->type() == QEvent::ToolTip && filterTip) {
      const auto* help = static_cast<QHelpEvent*>(event);
      const int section = filterAt(help->pos());
      if (section >= 0) {
        QToolTip::showText(help->globalPos(), filterTip(section), viewport(), filterRect(section));
        return true;
      }
    }
    return QHeaderView::viewportEvent(event);
  }

private:
  // The filter button's strip at a column's right end, the button in it.
  static constexpr int kButton = 18;
  static constexpr int kMargin = 3;
  static constexpr int kStrip = kButton + 2 * kMargin;

  int filterAt(const QPoint& at) const {
    const int section = logicalIndexAt(at);
    return section >= 0 && filterRect(section).contains(at) ? section : -1;
  }

  QVector<bool> m_filtered;
  int m_pressedFilter = -1;
};

QStringList propertyKeys(const QString& typed) {
  QStringList keys;
  for (const QString& key : typed.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    if (!key.trimmed().isEmpty()) {
      keys << key.trimmed();
    }
  }
  return keys;
}

QVector<ListTable> partsListTables(const QJsonObject& answer, const QJsonObject& cut, const QStringList& keys,
                                   const LengthFormat& units) {
  ListTable parts{QObject::tr("Bill of Materials"),
                  {QObject::tr("Quantity"), QObject::tr("Component"), QObject::tr("Supplier"),
                   QObject::tr("Part Number"),
                   QObject::tr("Supplier Part Numbers"), QObject::tr("Library"), QObject::tr("Version"),
                   QObject::tr("License")},
                  {}};
  // Timber (mitcad#478): the material and grade of the cut list's timber
  // rows, by the components they list; the columns only with timber.
  const bool timber = cut.value(QStringLiteral("timber")).toBool();
  QHash<QString, QJsonObject> material;
  if (timber) {
    parts.columns << QObject::tr("Material") << QObject::tr("Grade");
    for (const QJsonValue& value : cut.value(QStringLiteral("rows")).toArray()) {
      const QJsonObject row = value.toObject();
      if (text(row, "kind") != QStringLiteral("timber")) {
        continue;
      }
      for (const QJsonValue& component : row.value(QStringLiteral("components")).toArray()) {
        material.insert(component.toString(), row.value(QStringLiteral("material")).toObject());
      }
    }
  }
  // The product links in the region chosen in Preferences (mitcad#950),
  // after the suppliers' part numbers, when a row has any.
  const QJsonArray listed = answer.value(QStringLiteral("rows")).toArray();
  const bool linked = std::any_of(listed.cbegin(), listed.cend(),
                                  [](const QJsonValue& row) { return !productUrls(row.toObject()).isEmpty(); });
  if (linked) {
    parts.columns.insert(5, QObject::tr("Product Pages"));
  }
  // A structured or parts-only view (mitcad#1985): each row's item number
  // first and its mass of one after the component, indented by its level
  // in the structured view.
  const QString view = answer.value(QStringLiteral("view")).toString();
  const bool numbered = view == QStringLiteral("structured") || view == QStringLiteral("parts");
  if (numbered) {
    parts.columns.insert(2, massHeader(listMassUnit(units), QT_TRANSLATE_NOOP("QObject", "Mass (kg)"),
                                       QT_TRANSLATE_NOOP("QObject", "Mass (%1)")));
    parts.columns.prepend(QObject::tr("Item"));
  }
  // The gear drive a part belongs to (mitcad#2827), before the property
  // columns, only when the design has gear drives.
  const bool drives = std::any_of(listed.cbegin(), listed.cend(), [](const QJsonValue& row) {
    return row.toObject().value(QStringLiteral("gear_drive")).isObject();
  });
  if (drives) {
    parts.columns << QObject::tr("Gear Drive");
  }
  parts.columns << keys;
  parts.nameColumn = numbered ? 2 : 1;
  // The Project scope (mitcad#3538): a Design column first, so that rows of
  // equal names in several designs are told apart.
  const bool project = answer.value(QStringLiteral("project")).toBool();
  if (project) {
    parts.columns.prepend(QObject::tr("Design"));
    ++parts.nameColumn;
  }
  for (const QJsonValue& value : listed) {
    const QJsonObject row = value.toObject();
    // The suppliers' articles of the part's row (mitcad#949): "Würth 0084 6
    // 8 (8.8 zinc-plated); ...".
    QStringList cells{countText(row.value(QStringLiteral("quantity"))),
                      text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                      text(row, "supplier"),
                      text(row, "part_number"),
                      rowSupplierPartsText(row),
                      text(row, "library"),
                      text(row, "version"),
                      text(row, "license_name").isEmpty() ? text(row, "license") : text(row, "license_name")};
    if (linked) {
      cells.insert(5, productUrls(row).join(QLatin1Char(' ')));
    }
    if (timber) {
      const QJsonObject own = material.value(text(row, "component"));
      cells << text(own, "species") << text(own, "grade");
    }
    if (numbered) {
      const int level = std::max(1, row.value(QStringLiteral("level")).toInt(1));
      cells[1] = QString(2 * (level - 1), QLatin1Char(' ')) + cells[1];
      // A Reference counts for no quantity (mitcad#1985).
      if (text(row, "bom_structure") == QStringLiteral("Reference")) {
        cells[0] = QObject::tr("Ref");
      }
      cells.insert(2, listMassText(row.value(QStringLiteral("mass")), units));
      cells.prepend(text(row, "item"));
    }
    if (drives) {
      cells << text(row.value(QStringLiteral("gear_drive")).toObject(), "name");
    }
    // The chosen property keys (mitcad#496): empty where the part has none.
    const QJsonObject properties = row.value(QStringLiteral("properties")).toObject();
    // The same values without thousands separators for the CSV
    // (mitcad#4791), while the design groups digits.
    const QJsonObject plain = row.value(QStringLiteral("properties_plain")).toObject();
    QStringList csv = cells;
    for (const QString& key : keys) {
      cells << properties.value(key).toString();
      csv << (plain.contains(key) ? plain.value(key).toString() : properties.value(key).toString());
    }
    // The Project scope (mitcad#3538): the row's design first.
    if (project) {
      cells.prepend(text(row, "design"));
      csv.prepend(text(row, "design"));
    }
    parts.rows.append(cells);
    parts.csvRows.append(csv);
    QStringList names;
    for (const QJsonValue& name : row.value(QStringLiteral("group_names")).toArray()) {
      names << name.toString();
    }
    parts.tooltips.append(names.join(QLatin1Char('\n')));
  }
  return {parts};
}

BuildListsDialog::BuildListsDialog(const CommandContext& model, const QString& design, Page page, QWidget* parent,
                                   DocumentHost* host)
    : QDialog(parent), m_model(model), m_host(host), m_design(design) {
  // The project the design is in, for the Project scope and part numbering
  // (mitcad#3538).
  if (m_host != nullptr) {
    m_project = m_host->projectBom();
  }
  setWindowTitle(page == Page::CutList      ? tr("Cut List")
                 : page == Page::SheetMetal ? tr("Sheet Parts")
                 : page == Page::Welds      ? tr("Welds")
                                            : tr("Bill of Materials"));
  resize(980, 600);
  auto* layout = new QVBoxLayout(this);
  m_tabs = new QTabWidget;
  layout->addWidget(m_tabs, 1);

  auto* cutPage = new QWidget;
  auto* cut = new QVBoxLayout(cutPage);
  auto* options = new QFormLayout;
  // In the design's unit (mitcad#4287): load() sets its unit, range and
  // first value (3 mm, 1/8 in in an inch design).
  m_kerf = new KerfSpinBox;
  m_kerf->setObjectName(QStringLiteral("cutListKerf"));
  m_kerf->setToolTip(tr("What each saw cut takes from the stock, for the stock pieces needed"));
  options->addRow(tr("&Kerf:"), m_kerf);
  cut->addLayout(options);
  const QStringList names{QStringLiteral("cutListRows"), QStringLiteral("cutListStock"), QStringLiteral("cutListOther")};
  const QStringList headings{tr("Cut components"), tr("Stock"), tr("Other components")};
  for (int i = 0; i < names.size(); ++i) {
    cut->addWidget(new QLabel(QStringLiteral("<b>%1</b>").arg(headings[i])));
    QTableWidget* table = newTable(names[i]);
    m_cutTables.append(table);
    cut->addWidget(table, i == 0 ? 3 : 1);
  }
  // End caps' plates (mitcad#2243) and the frames' plates (mitcad#7286),
  // shown when the design has them.
  m_platesBox = new QWidget;
  auto* platesLayout = new QVBoxLayout(m_platesBox);
  platesLayout->setContentsMargins(0, 0, 0, 0);
  m_platesHeading = new QLabel(QStringLiteral("<b>%1</b>").arg(tr("End cap plates")));
  platesLayout->addWidget(m_platesHeading);
  QTableWidget* platesTable = newTable(QStringLiteral("cutListPlates"));
  m_cutTables.append(platesTable);
  platesLayout->addWidget(platesTable);
  cut->addWidget(m_platesBox, 1);
  m_platesBox->setVisible(false);
  // The panels as cut (mitcad#2604), shown when the design has them.
  m_panelsBox = new QWidget;
  auto* panelsLayout = new QVBoxLayout(m_panelsBox);
  panelsLayout->setContentsMargins(0, 0, 0, 0);
  panelsLayout->addWidget(new QLabel(QStringLiteral("<b>%1</b>").arg(tr("Panels"))));
  QTableWidget* panelsTable = newTable(QStringLiteral("cutListPanels"));
  m_cutTables.append(panelsTable);
  panelsLayout->addWidget(panelsTable);
  // Shop drawings of the wooden parts (mitcad#2604, step 5): a drawing
  // with a sheet per part, its joints in its views and notes.
  auto* shopRow = new QHBoxLayout;
  auto* shopButton = new QPushButton(tr("&Shop Drawings"));
  shopButton->setObjectName(QStringLiteral("cutListShopDrawings"));
  shopButton->setToolTip(tr("Makes a drawing with a sheet for each wooden part, its joints shown and listed"));
  m_shopNote = new QLabel;
  m_shopNote->setObjectName(QStringLiteral("cutListShopNote"));
  shopRow->addWidget(shopButton);
  shopRow->addWidget(m_shopNote, 1);
  panelsLayout->addLayout(shopRow);
  connect(shopButton, &QPushButton::clicked, this, &BuildListsDialog::addShopDrawings);
  cut->addWidget(m_panelsBox, 1);
  m_panelsBox->setVisible(false);
  m_tabs->addTab(cutPage, tr("Cut List"));

  auto* partsPage = new QWidget;
  auto* parts = new QVBoxLayout(partsPage);
  // Columns of property values (mitcad#496): the keys typed here.
  auto* columns = new QFormLayout;
  m_columns = new QLineEdit(lastPropertyColumns());
  m_columns->setObjectName(QStringLiteral("buildPartsColumns"));
  m_columns->setPlaceholderText(tr("Property keys, separated by commas: Mark, Pset_WallCommon/FireRating, Mass"));
  m_columns->setToolTip(tr("A column per key with each component's value: its own, its library's or computed"));
  columns->addRow(tr("Property co&lumns:"), m_columns);
  parts->addLayout(columns);
  m_groupIdentical = new QCheckBox(tr("Group identical parts"));
  m_groupIdentical->setObjectName(QStringLiteral("buildPartsGroupIdentical"));
  m_groupIdentical->setToolTip(tr("Combine equal measured geometry and material in this report; the design is unchanged"));
  m_groupIdentical->setChecked(QSettings().value(QStringLiteral("build/groupIdenticalParts"), false).toBool());
  parts->addWidget(m_groupIdentical);
  // The view (mitcad#1985): every component as before, or as the assembly
  // nests them, or the parts only, both applying the BOM Structures; the
  // rows of one kind (mitcad#1980) and of one BOM Structure (the model's
  // `parts_list` filters them).
  auto* filters = new QHBoxLayout;
  // The Scope (mitcad#3538): this design's parts, or those of every design
  // of its project; only for a design in a project.
  m_scope = new QComboBox;
  m_scope->setObjectName(QStringLiteral("buildPartsScope"));
  m_scope->setToolTip(tr("Lists this design's parts, or the parts of every design of its project"));
  m_scope->addItem(tr("Design"), QStringLiteral("design"));
  m_scope->addItem(tr("Project"), QStringLiteral("project"));
  auto* scopeLabel = new QLabel(tr("Sc&ope:"));
  scopeLabel->setBuddy(m_scope);
  const bool inProject = m_project && !m_project->root.isEmpty() && m_project->designs && m_project->read;
  scopeLabel->setVisible(inProject);
  m_scope->setVisible(inProject);
  filters->addWidget(scopeLabel);
  filters->addWidget(m_scope);
  if (inProject) {
    filters->addSpacing(12);
  }
  m_view = new QComboBox;
  m_view->setObjectName(QStringLiteral("buildPartsView"));
  m_view->setToolTip(tr("Lists every component, the components as the assembly nests them, or only the parts"));
  m_view->addItem(tr("Every component"), QStringLiteral("list"));
  m_view->addItem(tr("Structured"), QStringLiteral("structured"));
  m_view->addItem(tr("Parts only"), QStringLiteral("parts"));
  auto* viewLabel = new QLabel(tr("&View:"));
  viewLabel->setBuddy(m_view);
  filters->addWidget(viewLabel);
  filters->addWidget(m_view);
  filters->addSpacing(12);
  m_kind = new QComboBox;
  m_kind->setObjectName(QStringLiteral("buildPartsKind"));
  m_kind->setToolTip(tr("Lists only the components of the kind chosen, such as sheet parts or library parts"));
  m_kind->addItem(tr("All kinds"), QString());
  // Shown in words, sent as the model names them.
  const QList<QPair<QString, QString>> kinds{
      {tr("Sheet part"), QStringLiteral("Sheet part")}, {tr("Build profile"), QStringLiteral("Build profile")},
      {tr("Library part"), QStringLiteral("Library part")}, {tr("Imported"), QStringLiteral("Imported")},
      {tr("Solid"), QStringLiteral("Solid")},             {tr("Mixed"), QStringLiteral("Mixed")},
      {tr("Assembly"), QStringLiteral("Assembly")}};
  for (const auto& kind : kinds) {
    m_kind->addItem(kind.first, kind.second);
  }
  auto* kindLabel = new QLabel(tr("Kin&d:"));
  kindLabel->setBuddy(m_kind);
  m_structure = new QComboBox;
  m_structure->setObjectName(QStringLiteral("buildPartsStructure"));
  m_structure->setToolTip(tr("Lists only the components of the BOM Structure chosen, such as Normal or Purchased"));
  m_structure->addItem(tr("All structures"), QString());
  const QList<QPair<QString, QString>> structures{
      {tr("Normal"), QStringLiteral("Normal")},       {tr("Purchased"), QStringLiteral("Purchased")},
      {tr("Phantom"), QStringLiteral("Phantom")},     {tr("Reference"), QStringLiteral("Reference")},
      {tr("Inseparable"), QStringLiteral("Inseparable")}};
  for (const auto& structure : structures) {
    m_structure->addItem(structure.first, structure.second);
  }
  auto* structureLabel = new QLabel(tr("BOM &Structure:"));
  structureLabel->setBuddy(m_structure);
  filters->addWidget(kindLabel);
  filters->addWidget(m_kind);
  filters->addSpacing(12);
  filters->addWidget(structureLabel);
  filters->addWidget(m_structure);
  filters->addStretch(1);
  // The quick filters (mitcad#4627): how many rows they leave, and Clear
  // Filters, while a column is filtered.
  m_filterNote = new QLabel;
  m_filterNote->setObjectName(QStringLiteral("buildPartsFilterNote"));
  m_filterNote->setVisible(false);
  m_clearFilters = new QPushButton(tr("Clear &Filters"));
  m_clearFilters->setObjectName(QStringLiteral("buildPartsClearFilters"));
  m_clearFilters->setToolTip(tr("Shows every row of the list again"));
  m_clearFilters->setVisible(false);
  filters->addWidget(m_filterNote);
  filters->addWidget(m_clearFilters);
  parts->addLayout(filters);
  // Sorting and the quick filters (mitcad#4627): a header's click sorts by
  // its column, its filter button filters it.
  m_partsHeader = new BomHeader;
  m_partsTable = newTable(QStringLiteral("buildPartsList"), m_partsHeader);
  // After the header is the table's: a table without sorting of its own
  // hides the indicator when it takes a header.
  m_partsHeader->setSortIndicatorShown(true);
  m_partsHeader->setSortIndicator(-1, Qt::AscendingOrder);
  m_partsHeader->onFilter = [this](int column) { openFilter(column); };
  m_partsHeader->filterTip = [this](int column) {
    const QString filter = m_filters.value(m_parts.isEmpty() ? QString() : m_parts.first().columns.value(column));
    return filter.isEmpty() ? tr("Filters the rows by this column: text anywhere in it, * and ? as wildcards")
                            : tr("Filtered by “%1”").arg(filter);
  };
  parts->addWidget(m_partsTable, 1);
  // The filter of the current cell's column from the keyboard.
  auto* findKey = new QShortcut(QKeySequence::Find, m_partsTable);
  findKey->setContext(Qt::WidgetWithChildrenShortcut);
  connect(findKey, &QShortcut::activated, this,
          [this] { openFilter(std::max(0, m_partsTable->currentColumn())); });
  // Editing (mitcad#3538): a Part Number, Supplier or property cell that
  // can be set is typed in place; why another cannot, in its tooltip and
  // the note below the table after a try.
  m_partsNote = new QLabel;
  m_partsNote->setObjectName(QStringLiteral("buildPartsNote"));
  m_partsNote->setWordWrap(true);
  m_partsNote->setTextFormat(Qt::PlainText);
  m_partsNote->setVisible(false);
  m_assign = new QPushButton(tr("Assign &Missing Part Numbers"));
  m_assign->setObjectName(QStringLiteral("buildPartsAssign"));
  m_assign->setToolTip(tr("Gives each part listed without a part number the next number of the project's "
                          "part numbering"));
  m_assign->setVisible(false);
  if (m_host != nullptr) {
    m_partsTable->setEditTriggers(QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                                  QAbstractItemView::AnyKeyPressed);
    auto* noteRow = new QHBoxLayout;
    noteRow->addWidget(m_partsNote, 1);
    noteRow->addWidget(m_assign);
    // The design's purchased items (mitcad#5005): added here, and edited
    // or removed from a row's menu.
    m_addPurchased = new QPushButton(tr("Add Pu&rchased Item…"));
    m_addPurchased->setObjectName(QStringLiteral("buildPartsAddPurchased"));
    m_addPurchased->setToolTip(tr("Adds something bought but not modeled, such as grease or paint, as a row"));
    noteRow->addWidget(m_addPurchased);
    parts->addLayout(noteRow);
    connect(m_addPurchased, &QPushButton::clicked, this, &BuildListsDialog::addPurchasedRow);
    m_partsTable->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(m_partsTable, &QWidget::customContextMenuRequested, this, &BuildListsDialog::partsMenu);
  } else {
    parts->addWidget(m_partsNote);
    m_assign->setParent(partsPage);
  }
  m_tabs->addTab(partsPage, tr("Bill of Materials"));

  // The Sheet Metal list (mitcad#1980): each sheet part's developed blank.
  auto* sheetPage = new QWidget;
  auto* sheet = new QVBoxLayout(sheetPage);
  m_sheetTable = newTable(QStringLiteral("buildSheetMetalList"));
  sheet->addWidget(m_sheetTable, 1);
  auto* toSheet = new QHBoxLayout;
  m_cutSheet = new QComboBox;
  m_cutSheet->setObjectName(QStringLiteral("sheetMetalCutSheet"));
  m_cutSheet->setToolTip(tr("The cut sheet the Flat Patterns go onto: a new one or one of the design's"));
  auto* cutSheetLabel = new QLabel(tr("Cut s&heet:"));
  cutSheetLabel->setBuddy(m_cutSheet);
  auto* addButton = new QPushButton(tr("&Add All to Cut Sheet"));
  addButton->setObjectName(QStringLiteral("sheetMetalAddToCutSheet"));
  addButton->setToolTip(tr("Puts every sheet part's Flat Pattern on the cut sheet, as many as the design has"));
  m_sheetNote = new QLabel;
  m_sheetNote->setObjectName(QStringLiteral("sheetMetalNote"));
  toSheet->addWidget(cutSheetLabel);
  toSheet->addWidget(m_cutSheet);
  toSheet->addWidget(addButton);
  toSheet->addWidget(m_sheetNote, 1);
  sheet->addLayout(toSheet);
  m_tabs->addTab(sheetPage, tr("Sheet Parts"));
  // The Welds list (mitcad#2644): the design's welds with their lengths
  // and masses, and their totals.
  auto* weldsPage = new QWidget;
  auto* weldsLayout = new QVBoxLayout(weldsPage);
  m_weldsTable = newTable(QStringLiteral("buildWeldsList"));
  weldsLayout->addWidget(m_weldsTable, 1);
  m_weldsTotal = new QLabel;
  m_weldsTotal->setObjectName(QStringLiteral("buildWeldsTotal"));
  weldsLayout->addWidget(m_weldsTotal);
  m_tabs->addTab(weldsPage, tr("Welds"));
  m_tabs->setCurrentIndex(page == Page::CutList      ? 0
                          : page == Page::SheetMetal ? 2
                          : page == Page::Welds      ? 3
                                                     : 1);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  auto* copy = buttons->addButton(tr("Copy as &CSV"), QDialogButtonBox::ActionRole);
  copy->setObjectName(QStringLiteral("listCopyCsv"));
  auto* saveCsv = buttons->addButton(tr("Save as CSV…"), QDialogButtonBox::ActionRole);
  saveCsv->setObjectName(QStringLiteral("listSaveCsv"));
  // The tables as aligned plain text, for an email (mitcad#1641).
  auto* copyTextButton = buttons->addButton(tr("Copy as &Text"), QDialogButtonBox::ActionRole);
  copyTextButton->setObjectName(QStringLiteral("listCopyText"));
  copyTextButton->setToolTip(tr("Copies the tab shown as plain text with its columns aligned, for an email"));
  auto* saveTextButton = buttons->addButton(tr("Save as Text…"), QDialogButtonBox::ActionRole);
  saveTextButton->setObjectName(QStringLiteral("listSaveText"));
  saveTextButton->setToolTip(tr("Saves the tab shown as a text file with its columns aligned"));
  auto* pdf =buttons->addButton(tr("Save as &PDF…"), QDialogButtonBox::ActionRole);
  pdf->setObjectName(QStringLiteral("listSavePdf"));
  // File › Print for the list (mitcad#1089): the window is modal, so it has
  // the button and the key itself.
  auto* printButton = buttons->addButton(tr("Pr&int…"), QDialogButtonBox::ActionRole);
  printButton->setObjectName(QStringLiteral("listPrint"));
  printButton->setToolTip(tr("Prints the tab shown as its PDF lays it out"));
  // The Bill of Materials as one supplier's order (mitcad#6166).
  m_order = buttons->addButton(tr("Ord&er List…"), QDialogButtonBox::ActionRole);
  m_order->setObjectName(QStringLiteral("listOrder"));
  connect(m_order, &QPushButton::clicked, this, &BuildListsDialog::showOrderList);
  const auto orderState = [this] {
    const bool parts = m_tabs->currentIndex() == 1;
    m_order->setEnabled(parts);
    m_order->setToolTip(parts ? tr("Lists the parts shown as an order for one supplier, one article a line")
                              : tr("Made from the Bill of Materials tab"));
  };
  orderState();
  connect(m_tabs, &QTabWidget::currentChanged, this, orderState);
  auto* printKey = new QShortcut(QKeySequence::Print, this);
  connect(printKey, &QShortcut::activated, this, &BuildListsDialog::print);
  connect(printButton, &QPushButton::clicked, this, &BuildListsDialog::print);
  mac::styleDialogButtons(buttons);
  layout->addWidget(buttons);
  connect(copy, &QPushButton::clicked, this, &BuildListsDialog::copyCsv);
  connect(saveCsv, &QPushButton::clicked, this, &BuildListsDialog::saveCsv);
  connect(copyTextButton, &QPushButton::clicked, this, &BuildListsDialog::copyText);
  connect(saveTextButton, &QPushButton::clicked, this, &BuildListsDialog::saveText);
  connect(m_groupIdentical, &QCheckBox::toggled, this, [this](bool checked) {
    QSettings().setValue(QStringLiteral("build/groupIdenticalParts"), checked);
    load();
  });
  connect(pdf, &QPushButton::clicked, this, &BuildListsDialog::savePdf);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  // A double click or Return on a row's product pages opens one (a menu
  // of them when there are several, mitcad#950).
  // The links are the listed row's, whatever its place on screen
  // (mitcad#4627).
  connect(m_partsTable, &QAbstractItemView::activated, this, [this](const QModelIndex& index) {
    const QTableWidgetItem* heading = m_partsTable->horizontalHeaderItem(index.column());
    const int listed = listedRow(index.row());
    if (heading == nullptr || heading->text() != QObject::tr("Product Pages") || listed < 0) {
      return;
    }
    const QRect cell = m_partsTable->visualRect(index);
    openProductLinks(this, m_partsTable->viewport()->mapToGlobal(cell.bottomLeft()), productUrls(m_partRows.at(listed)));
  });
  connect(m_partsHeader, &QHeaderView::sectionClicked, this, &BuildListsDialog::sortClicked);
  connect(m_clearFilters, &QPushButton::clicked, this, &BuildListsDialog::clearFilters);
  connect(m_kerf, &QDoubleSpinBox::valueChanged, this, [this] { load(); });
  connect(m_kind, &QComboBox::currentIndexChanged, this, [this] { load(); });
  connect(m_structure, &QComboBox::currentIndexChanged, this, [this] { load(); });
  connect(m_view, &QComboBox::currentIndexChanged, this, [this] { load(); });
  // Editing and the Project scope (mitcad#3538).
  connect(m_scope, &QComboBox::currentIndexChanged, this, [this] {
    qInfo().noquote() << QStringLiteral("Build BOM scope: %1").arg(m_scope->currentData().toString());
    m_partsNote->clear();
    m_partsNote->setVisible(false);
    load();
  });
  connect(m_partsTable, &QTableWidget::itemChanged, this, &BuildListsDialog::cellChanged);
  connect(m_assign, &QPushButton::clicked, this, &BuildListsDialog::assignMissingNumbers);
  connect(addButton, &QPushButton::clicked, this, &BuildListsDialog::addToCutSheet);
  connect(m_columns, &QLineEdit::editingFinished, this, [this] {
    if (propertyKeys(m_columns->text()) != propertyKeys(lastPropertyColumns())) {
      lastPropertyColumns() = m_columns->text();
      load();
    }
  });
  connect(m_tabs, &QTabWidget::currentChanged, this, [this](int index) {
    qInfo().noquote() << QStringLiteral("Build lists tab: %1").arg(m_tabs->tabText(index).remove(QLatin1Char('&')));
    QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
  });
  loadCutSheets();
  readNumbering();
  load();
  mac::styleDialog(this);
}

bool BuildListsDialog::readUnits() {
  const LengthFormat units = m_model.lengthFormat();
  const QString unit = units.unit.isEmpty() ? QStringLiteral("mm") : units.unit;
  if (m_unitsRead && unit == m_units.unit && units.display == m_units.display) {
    return false;
  }
  // The kerf keeps its length in the new unit; at first 3 mm, a sensible
  // value of another unit (1/8 in).
  const double kerf = m_unitsRead ? m_kerf->value() * lengthUnitSize(m_units.unit)
                                  : (millimetreUnit(unit) ? 3.0 : niceLength(3.0, unit) * lengthUnitSize(unit));
  m_units = LengthFormat{unit, units.display};
  m_unitsRead = true;
  const bool blocked = m_kerf->blockSignals(true);
  m_kerf->setUnit(unit);
  m_kerf->setValue(kerf / lengthUnitSize(unit));
  m_kerf->blockSignals(blocked);
  qInfo().noquote() << QStringLiteral("Build lists units: %1, %2").arg(unit, lengthDisplayName(m_units.display));
  return true;
}

void BuildListsDialog::changeEvent(QEvent* event) {
  QDialog::changeEvent(event);
  // The design's unit changed while the window was open (mitcad#4287): the
  // tables again in the new unit.
  if (event->type() != QEvent::ActivationChange || !isActiveWindow() || !m_unitsRead) {
    return;
  }
  const LengthFormat units = m_model.lengthFormat();
  const QString unit = units.unit.isEmpty() ? QStringLiteral("mm") : units.unit;
  if (unit != m_units.unit || units.display != m_units.display) {
    load();
  }
}

void BuildListsDialog::load() {
  // The design's length unit and display (mitcad#4287), read each time:
  // the tables follow a change of Manage › Design › Units….
  readUnits();
  const LengthFormat& units = m_units;
  const double kerf = m_kerf->value() * lengthUnitSize(units.unit);
  // A length of the logs with its unit after it; a fractional text has its
  // marks.
  const QString unitSuffix =
      units.display == LengthDisplay::Decimal ? QLatin1Char(' ') + listLengthUnit(units) : QString();
  const QString massSuffix = QLatin1Char(' ') + listMassUnit(units);
  const bool imperial = imperialLists(units);
  const QStringList keys = propertyKeys(m_columns->text());
  QJsonObject cut;
  QJsonObject parts;
  try {
    cut = m_model.queryObject({{QStringLiteral("query"), QStringLiteral("build_cut_list")},
                               {QStringLiteral("kerf"), kerf},
                               {QStringLiteral("welds"), true}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Cut list not read: %1").arg(logname::text(errorText(error)));
  }
  try {
    // Group identical parts combines equal parts in every view: the list,
    // the parts-only view across the design, the structured view among
    // siblings (mitcad#2215).
    const QString view = m_view->currentData().toString();
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("parts_list")},
                      {QStringLiteral("group_identical"), m_groupIdentical->isChecked()},
                      {QStringLiteral("view"), view},
                      // What Order List… needs of each row (mitcad#6166).
                      {QStringLiteral("order"), true}};
    // In a project, which may number its parts: equal library parts have one
    // number (mitcad#7323).
    if (m_project && !m_project->root.isEmpty()) {
      query.insert(QStringLiteral("equal_parts"), true);
    }
    if (!keys.isEmpty()) {
      query.insert(QStringLiteral("properties"), QJsonArray::fromStringList(keys));
    }
    // The filters (mitcad#1980).
    const QString kind = m_kind->currentData().toString();
    if (!kind.isEmpty()) {
      QJsonArray kinds;
      kinds.append(kind);
      query.insert(QStringLiteral("kind"), kinds);
    }
    const QString structure = m_structure->currentData().toString();
    if (!structure.isEmpty()) {
      QJsonArray wanted;
      wanted.append(structure);
      query.insert(QStringLiteral("bom_structure"), wanted);
    }
    // The Project scope (mitcad#3538): every design's rows.
    parts = projectScope() ? projectParts(query) : m_model.queryObject(query);
    // The articles' product links (mitcad#950).
    parts.insert(QStringLiteral("rows"), rowsWithProductLinks(parts.value(QStringLiteral("rows")).toArray()));
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Parts list not read: %1").arg(logname::text(errorText(error)));
  }
  QJsonObject sheets;
  try {
    sheets = m_model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_metal_list")}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Sheet metal list not read: %1").arg(logname::text(errorText(error)));
  }
  m_sheetRows = sheets.value(QStringLiteral("rows")).toArray();
  m_cut = cutListTables(cut, units);
  m_parts = partsListTables(parts, cut, keys, units);
  m_sheets = sheetMetalTables(sheets, units);
  fill(m_sheetTable, m_sheets.first());
  // The welds (mitcad#2644), as the cut list's answer carries them.
  const QJsonArray welds = cut.value(QStringLiteral("welds")).toArray();
  m_welds = weldsTables(welds, units);
  fill(m_weldsTable, m_welds.isEmpty() ? ListTable{} : m_welds.first());
  if (m_welds.isEmpty()) {
    m_weldsTotal->setText(tr("The design has no welds."));
  } else {
    const QStringList& total = m_welds.first().rows.last();
    m_weldsTotal->setText(tr("%n weld(s): %1 long, %2 of filler", nullptr, static_cast<int>(welds.size()))
                              .arg(total.value(7) + unitSuffix, total.value(9) + massSuffix));
  }
  if (!m_welds.isEmpty()) {
    for (const QStringList& row : std::as_const(m_welds.first().rows)) {
      qInfo().noquote() << QStringLiteral("Welds row: %1: %2, %3, %4, %5 weld(s), %6, %7%8")
                               .arg(row.value(0), row.value(1), row.value(4), row.value(5) + unitSuffix, row.value(6),
                                    row.value(7) + unitSuffix, row.value(9) + massSuffix,
                                    row.value(11).isEmpty() ? QString() : QStringLiteral(": ") + row.value(11));
    }
  }
  qInfo().noquote() << QStringLiteral("Welds list: %1 weld(s)").arg(welds.size());
  for (int i = 0; i < 3 && i < m_cut.size() && i < m_cutTables.size(); ++i) {
    fill(m_cutTables[i], m_cut[i]);
  }
  // End caps' plates (mitcad#2243) and the panels (mitcad#2604): the tables
  // after the first three, each when there are any, found by their titles.
  const auto extra = [this](const QString& title) -> const ListTable* {
    for (int i = 3; i < m_cut.size(); ++i) {
      if (m_cut[i].heading == title) {
        return &m_cut[i];
      }
    }
    return nullptr;
  };
  const ListTable* framePlates = extra(QObject::tr("Plates"));
  const ListTable* plates = framePlates != nullptr ? framePlates : extra(QObject::tr("End Cap Plates"));
  const ListTable* panels = extra(QObject::tr("Panels"));
  if (m_cutTables.size() > 4) {
    fill(m_cutTables[3], plates != nullptr ? *plates : ListTable{});
    fill(m_cutTables[4], panels != nullptr ? *panels : ListTable{});
  }
  if (m_platesBox != nullptr) {
    m_platesBox->setVisible(plates != nullptr);
    m_platesHeading->setText(
        QStringLiteral("<b>%1</b>").arg(framePlates != nullptr ? tr("Plates") : tr("End cap plates")));
  }
  if (m_panelsBox != nullptr) {
    m_panelsBox->setVisible(panels != nullptr);
  }
  if (plates != nullptr) {
    for (const QStringList& row : plates->rows) {
      const QString holes = row.value(8);
      qInfo().noquote() << QStringLiteral("Cut list plates: %1 x %2, %3, %4%5")
                               .arg(row[0], row[1], row[4] + unitSuffix, row[6],
                                    holes.isEmpty() ? QString() : QStringLiteral(", holes ") + holes);
    }
  }
  if (panels != nullptr) {
    for (const QStringList& row : panels->rows) {
      qInfo().noquote() << QStringLiteral("Cut list panel: %1 x %2, %3 x %4 x %5, grain %6, joinery %7")
                               .arg(row[0], row[1], row[2], row[3], row[4] + unitSuffix, row[5],
                                    row[7].isEmpty() ? QStringLiteral("none") : withPlainSpaces(row[7]));
      // Its edge banding (mitcad#2604, step 5).
      if (!row[8].isEmpty()) {
        qInfo().noquote() << QStringLiteral("Cut list panel banding: %1: %2, before banding %3")
                                 .arg(row[1], withPlainSpaces(row[8]), withPlainSpaces(row[9]) + unitSuffix);
      }
    }
  }
  // The rows as listed, for editing (mitcad#3538).
  m_partRows.clear();
  for (const QJsonValue& value : parts.value(QStringLiteral("rows")).toArray()) {
    m_partRows.append(value.toObject());
  }
  m_partKeys = keys;
  // The design's own purchased items (mitcad#5005): their rows' cells can
  // be typed in.
  m_ownItems = QJsonArray();
  m_ownNames.clear();
  m_root = QJsonValue(QJsonValue::Undefined);
  if (m_host != nullptr) {
    m_ownItems = designPurchasedItems(m_model, &m_root);
    for (const QJsonValue& value : std::as_const(m_ownItems)) {
      m_ownNames << value.toObject().value(QStringLiteral("designation")).toString();
    }
  }
  // Shown as sorted and filtered (mitcad#4627), the cells that can be set
  // marked.
  showParts(true);
  if (m_orderList) {
    m_orderList->setRows(orderRows());
  }
  // For UI tests: what the lists hold; a frame's members with their frame
  // (mitcad#522, the last column).
  const bool byFrame = !m_cut[0].columns.isEmpty() && m_cut[0].columns.last() == QObject::tr("Frame");
  for (const QStringList& row : std::as_const(m_cut[0].rows)) {
    if (row[0].isEmpty()) {
      continue; // the timber's totals (mitcad#478)
    }
    QString frame = byFrame && !row.last().isEmpty() ? QStringLiteral(", frame ") + row.last() : QString();
    // How its ends are ordered with their holes (mitcad#7472).
    if (const qsizetype code = m_cut[0].columns.indexOf(QObject::tr("Code at End A")); code >= 0 && code + 1 < row.size()) {
      frame += QStringLiteral(", codes A %1, B %2")
                   .arg(row[code].isEmpty() ? QStringLiteral("none") : row[code],
                        row[code + 1].isEmpty() ? QStringLiteral("none") : row[code + 1]);
    }
    qInfo().noquote() << QStringLiteral("Cut list row: %1 x %2, %3, A %4, B %5%6%7")
                             .arg(row[0], row[1], row[2] + unitSuffix, row[3], row[4],
                                  row[5].isEmpty() ? QString() : QStringLiteral(", machining ") + withPlainSpaces(row[5]),
                                  withPlainSpaces(frame));
  }
  for (const QStringList& row : std::as_const(m_cut[1].rows)) {
    qInfo().noquote() << QStringLiteral("Cut list stock: %1, %2 stock x %3, pieces %4, offcut %5")
                             .arg(row[0], row[1] + unitSuffix, row[3], row[2], row[4]);
  }
  // Timber (mitcad#478): its columns, the totals and the stock per size.
  if (cut.value(QStringLiteral("timber")).toBool()) {
    for (const QStringList& row : std::as_const(m_cut[0].rows)) {
      if (row.size() > 16 && !row[10].isEmpty()) {
        qInfo().noquote() << QStringLiteral("Cut list timber row: %1: %2 %3 %4, nominal %5, actual %6, %7, %8")
                                 .arg(row[1], row[10], row[11].isEmpty() ? QStringLiteral("(no grade)") : row[11], row[12],
                                      withPlainSpaces(row[13]), withPlainSpaces(row[14]) + unitSuffix,
                                      row[15] + (imperial ? QStringLiteral(" ft") : QStringLiteral(" m")),
                                      row[16] + (imperial ? QStringLiteral(" board feet") : QStringLiteral(" m3")));
      }
    }
    const QJsonObject totals = cut.value(QStringLiteral("totals")).toObject();
    qInfo().noquote() << QStringLiteral("Cut list timber: %1 m, %2 m3, %3 kg; columns %4")
                             .arg(metresText(totals.value(QStringLiteral("running_metres"))),
                                  volumeText(totals.value(QStringLiteral("volume"))),
                                  massText(totals.value(QStringLiteral("mass"))), m_cut[0].columns.join(QStringLiteral(", ")));
    for (const QStringList& row : std::as_const(m_cut[1].rows)) {
      if (row.size() > 7) {
        qInfo().noquote() << QStringLiteral("Cut list timber stock: %1 %2: %3").arg(row[0], row[6], row[7]);
      }
    }
    // Profiled boards (mitcad#477): the profile, cover width and area.
    if (cut.value(QStringLiteral("profiled")).toBool()) {
      for (const QStringList& row : std::as_const(m_cut[0].rows)) {
        if (row.size() > 19 && !row[17].isEmpty()) {
          qInfo().noquote() << QStringLiteral("Cut list profiled row: %1: %2, cover %3, %4")
                                   .arg(row[1], row[17], row[18] + unitSuffix,
                                        row[19] + (imperial ? QStringLiteral(" ft2") : QStringLiteral(" m2")));
        }
      }
      qInfo().noquote() << QStringLiteral("Cut list profiled boards: %1 m2")
                               .arg(areaText(totals.value(QStringLiteral("area"))));
    }
  } else {
    qInfo().noquote() << QStringLiteral("Cut list: no timber columns");
  }
  qInfo().noquote() << QStringLiteral("Cut list: %1 row(s), %2 stock, %3 other part(s), kerf %4 mm")
                           .arg(m_cut[0].rows.size())
                           .arg(m_cut[1].rows.size())
                           .arg(m_cut[2].rows.size())
                           .arg(kerf);
  qInfo().noquote() << QStringLiteral("Build parts list: %1 row(s)").arg(m_parts.first().rows.size());
  // The filters (mitcad#1980).
  qInfo().noquote() << QStringLiteral("Build parts list filter: kind %1, structure %2")
                           .arg(m_kind->currentData().toString().isEmpty() ? QStringLiteral("all")
                                                                         : m_kind->currentData().toString(),
                                m_structure->currentData().toString().isEmpty()
                                    ? QStringLiteral("all")
                                    : m_structure->currentData().toString());
  // The view (mitcad#1985): its rows with their items, quantities and
  // structures, indented by level, and the design's totals.
  const bool numbered = m_view->currentData().toString() != QStringLiteral("list");
  // The Project scope's Design column comes first (mitcad#3538).
  const int at = (numbered ? 1 : 0) + (parts.value(QStringLiteral("project")).toBool() ? 1 : 0);
  qInfo().noquote() << QStringLiteral("Build parts list view: %1").arg(m_view->currentData().toString());
  if (numbered) {
    const QJsonArray viewRows = parts.value(QStringLiteral("rows")).toArray();
    for (const QJsonValue& value : viewRows) {
      const QJsonObject row = value.toObject();
      const int level = std::max(1, row.value(QStringLiteral("level")).toInt(1));
      const QString item = text(row, "item").isEmpty() ? QStringLiteral("-") : text(row, "item");
      qInfo().noquote() << QStringLiteral("Build BOM item: %1%2 %3 x %4 (%5)")
                               .arg(QString(2 * (level - 1), QLatin1Char(' ')), item,
                                    text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                                    countText(row.value(QStringLiteral("quantity"))), text(row, "bom_structure"));
    }
    const QJsonObject totals = parts.value(QStringLiteral("totals")).toObject();
    qInfo().noquote() << QStringLiteral("Build BOM totals: %1 kg").arg(massText(totals.value(QStringLiteral("mass"))));
  }
  // The Sheet Metal list (mitcad#1980).
  for (const QStringList& row : std::as_const(m_sheets.first().rows)) {
    const QString problem = row.value(9).isEmpty() ? QString() : QStringLiteral(": ") + row.value(9);
    qInfo().noquote() << QStringLiteral("Sheet metal row: %1 x %2 / %3: %4 %5, %6 x %7, %8, %9 bend(s)")
                                 .arg(row.value(0), row.value(1), row.value(2), row.value(3) + unitSuffix, row.value(4),
                                      row.value(5), row.value(6) + unitSuffix,
                                      row.value(7) + (imperial ? QStringLiteral(" in2") : QStringLiteral(" mm2")),
                                      row.value(8)) +
                             logname::text(problem);
  }
  qInfo().noquote() << QStringLiteral("Sheet metal list: %1 row(s)").arg(m_sheets.first().rows.size());
  const qsizetype pages = m_parts.first().columns.indexOf(QObject::tr("Product Pages"));
  if (pages >= 0) {
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      if (!row.value(pages).isEmpty()) {
        qInfo().noquote() << QStringLiteral("Build BOM product pages: %1: %2")
                                 .arg(row.value(1 + at).trimmed(), row.value(pages));
      }
    }
  }
  for (const QStringList& row : std::as_const(m_parts.first().rows)) {
    qInfo().noquote() << QStringLiteral("Build BOM row: %1 x %2").arg(row.value(at), row.value(1 + at).trimmed());
  }
  // The Project scope's rows by design, and each row's number (mitcad#3538).
  if (parts.value(QStringLiteral("project")).toBool()) {
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      qInfo().noquote() << QStringLiteral("Build BOM project row: %1: %2 x %3")
                               .arg(row.value(0), row.value(at), row.value(1 + at).trimmed());
    }
  }
  for (const QJsonObject& row : std::as_const(m_partRows)) {
    if (!text(row, "owner").isEmpty() || row.contains(QStringLiteral("equal_parts"))) {
      qInfo().noquote() << QStringLiteral("Build BOM part number: %1%2: %3")
                               .arg(text(row, "design").isEmpty() ? QString() : text(row, "design") + QLatin1Char('/'),
                                    text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation"),
                                    text(row, "part_number").isEmpty() ? QStringLiteral("(none)")
                                                                       : text(row, "part_number"));
    }
  }
  // The property columns (mitcad#496): the keys and each row's values.
  if (!keys.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Build parts list columns: %1").arg(keys.join(QStringLiteral(", ")));
    const int first = static_cast<int>(m_parts.first().columns.size() - keys.size());
    for (const QStringList& row : std::as_const(m_parts.first().rows)) {
      qInfo().noquote() << QStringLiteral("Build parts list row: %1: %2")
                               .arg(row.value(1 + at).trimmed(), row.mid(first).join(QStringLiteral(" | ")));
    }
  }
  QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
}

bool BuildListsDialog::projectScope() const {
  return m_project && m_scope != nullptr && !m_scope->isHidden() &&
         m_scope->currentData().toString() == QStringLiteral("project");
}

QJsonObject BuildListsDialog::projectParts(const QJsonObject& query) {
  QJsonArray rows;
  QStringList unread;
  QStringList readOnly;
  for (const QString& path : m_project->designs()) {
    const ProjectBomDesign design = m_project->read(path, query);
    if (!design.error.isEmpty()) {
      unread << design.name;
      qWarning().noquote() << QStringLiteral("Build BOM: %1 not read: %2").arg(path, logname::text(design.error));
      continue;
    }
    if (!design.readOnly.isEmpty()) {
      readOnly << design.name;
      qInfo().noquote() << QStringLiteral("Build BOM: %1 read-only: %2").arg(path, design.readOnly);
    }
    for (const QJsonValue& value : design.answer.value(QStringLiteral("rows")).toArray()) {
      QJsonObject row = value.toObject();
      row.insert(QStringLiteral("design"), design.name);
      row.insert(QStringLiteral("design_path"), path);
      if (!design.readOnly.isEmpty()) {
        row.insert(QStringLiteral("read_only"), design.readOnly);
      }
      rows.append(row);
    }
  }
  QStringList problems;
  if (!unread.isEmpty()) {
    problems << tr("Not read: %1.").arg(unread.join(QStringLiteral(", ")));
  }
  if (!readOnly.isEmpty()) {
    problems << tr("Read-only here: %1.").arg(readOnly.join(QStringLiteral(", ")));
  }
  m_partsProblem = problems.join(QLatin1Char(' '));
  QJsonObject answer{{QStringLiteral("rows"), rows}, {QStringLiteral("project"), true}};
  const QString view = query.value(QStringLiteral("view")).toString();
  if (view == QStringLiteral("structured") || view == QStringLiteral("parts")) {
    answer.insert(QStringLiteral("view"), view);
  }
  return answer;
}

void BuildListsDialog::readNumbering() {
  m_numbering = QJsonObject();
  if (m_project && !m_project->root.isEmpty() && m_project->partNumbers) {
    m_numbering = m_project->partNumbers();
  }
  const bool on = m_numbering.value(QStringLiteral("numbering")).isObject();
  m_assign->setVisible(m_host != nullptr && on);
}

QJsonObject BuildListsDialog::targetOf(int row, int column) const {
  if (m_host == nullptr || row < 0 || row >= m_partRows.size() || m_parts.isEmpty()) {
    return {};
  }
  const ListTable& list = m_parts.first();
  const QString heading = list.columns.value(column);
  const QJsonObject& listed = m_partRows[row];
  if (heading == QObject::tr("Part Number")) {
    return cellTarget(listed, BomCell::PartNumber);
  }
  if (heading == QObject::tr("Supplier")) {
    return cellTarget(listed, BomCell::Supplier);
  }
  const int first = static_cast<int>(list.columns.size() - m_partKeys.size());
  if (!m_partKeys.isEmpty() && column >= first) {
    return cellTarget(listed, BomCell::Property, m_partKeys.value(column - first));
  }
  return {};
}

void BuildListsDialog::markEditableCells() {
  const QString current = m_project ? m_project->currentPath : QString();
  m_uses = numberUses(m_numbering.value(QStringLiteral("numbers")).toArray(), m_partRows, current);
  const bool numbering = m_numbering.value(QStringLiteral("numbering")).isObject();
  const ListTable& list = m_parts.first();
  const int partColumn = static_cast<int>(list.columns.indexOf(QObject::tr("Part Number")));
  const int supplierColumn = static_cast<int>(list.columns.indexOf(QObject::tr("Supplier")));
  const int firstKey = static_cast<int>(list.columns.size() - m_partKeys.size());
  const bool blocked = m_partsTable->blockSignals(true);
  m_filling = true;
  for (int r = 0; r < m_partsTable->rowCount(); ++r) {
    // The listed row of the row on screen (mitcad#4627).
    const int listed = listedRow(r);
    const QJsonObject row = m_partRows.value(listed);
    for (int c = 0; c < m_partsTable->columnCount(); ++c) {
      QTableWidgetItem* item = m_partsTable->item(r, c);
      if (item == nullptr) {
        continue;
      }
      // A purchased item's row (mitcad#5005): its own cells.
      if (m_host != nullptr && !text(row, "purchased_item").isEmpty()) {
        markPurchasedCell(item, row, list.columns.value(c));
        continue;
      }
      const bool settable = c == partColumn || c == supplierColumn || (!m_partKeys.isEmpty() && c >= firstKey);
      const QJsonObject target = targetOf(listed, c);
      if (target.isEmpty()) {
        item->setFlags(item->flags() & ~Qt::ItemIsEditable);
        if (m_host == nullptr || !settable) {
          continue;
        }
        // Why not, in its tooltip.
        QString why;
        if (row.value(QStringLiteral("owners")).toInt() > 1) {
          const int owners = row.value(QStringLiteral("owners")).toInt();
          // Equal library parts are one row without the option too
          // (mitcad#7319).
          why = m_groupIdentical->isChecked()
                    ? tr("This row combines %n part(s): turn off Group identical parts to set them one by one", nullptr,
                         owners)
                    : tr("This row combines %n equal part(s): set the value in the Property Sets of each", nullptr,
                         owners);
        } else if (!text(row, "read_only").isEmpty()) {
          why = text(row, "read_only");
          if (why.endsWith(QLatin1Char('.'))) {
            why.chop(1); // a tooltip has no period
          }
        } else if (!text(row, "owner").isEmpty()) {
          why = tr("Worked out from the design or given by a library: it cannot be set here");
        }
        if (!why.isEmpty()) {
          item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
        }
        continue;
      }
      item->setFlags(item->flags() | Qt::ItemIsEditable);
      item->setData(Qt::UserRole, item->text());
      // A number another part has too (mitcad#3538), while the project
      // numbers its parts.
      if (numbering && c == partColumn) {
        const QString design = text(row, "design_path").isEmpty() ? current : text(row, "design_path");
        if (otherUse(m_uses, item->text(), design, text(row, "owner")) != nullptr) {
          const QString why = tr("Another part of the project has this number too");
          item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
          QFont font = item->font();
          font.setBold(true);
          item->setFont(font);
        }
      }
    }
  }
  m_filling = false;
  m_partsTable->blockSignals(blocked);
  // What is wrong with the list as a whole: designs not read or read-only,
  // numbers given to several parts.
  QStringList note;
  if (projectScope() && !m_partsProblem.isEmpty()) {
    note << m_partsProblem;
  }
  if (numbering) {
    const QStringList shared = sharedNumbers(m_uses);
    if (!shared.isEmpty()) {
      note << tr("Given to more than one part: %1.").arg(shared.join(QStringLiteral(", ")));
      qInfo().noquote() << QStringLiteral("Build BOM shared part numbers: %1").arg(shared.join(QStringLiteral(", ")));
    }
  }
  if (!note.isEmpty()) {
    m_partsNote->setText(note.join(QLatin1Char(' ')));
    m_partsNote->setVisible(true);
  }
}

void BuildListsDialog::cellChanged(QTableWidgetItem* item) {
  if (m_filling || item == nullptr || m_host == nullptr) {
    return;
  }
  // The listed row of the row on screen (mitcad#4627): sorted or filtered,
  // the edit goes to the part the row shows.
  const int r = listedRow(item->row());
  const int c = item->column();
  // A purchased item's cell (mitcad#5005).
  if (r >= 0 && !text(m_partRows.value(r), "purchased_item").isEmpty() && !m_parts.isEmpty()) {
    purchasedCellChanged(item, m_partRows.value(r), m_parts.first().columns.value(c));
    return;
  }
  const QJsonObject target = targetOf(r, c);
  if (target.isEmpty()) {
    return;
  }
  const QString typed = item->text().trimmed();
  if (typed == item->data(Qt::UserRole).toString().trimmed()) {
    return;
  }
  const QJsonObject row = m_partRows.value(r);
  const QString heading = m_parts.first().columns.value(c);
  const QString current = m_project ? m_project->currentPath : QString();
  const QString design = text(row, "design_path").isEmpty() ? current : text(row, "design_path");
  const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
  // A number another part of the project has, refused while the project
  // numbers its parts (mitcad#3538).
  if (heading == QObject::tr("Part Number") && m_numbering.value(QStringLiteral("numbering")).isObject() &&
      otherUse(m_uses, typed, design, text(row, "owner")) != nullptr) {
    m_partsNote->setText(tr("Another part of the project has the number %1: give this part another one.").arg(typed));
    m_partsNote->setVisible(true);
    qInfo().noquote() << QStringLiteral("Build BOM cell refused: %1 %2: %3 is taken")
                             .arg(logname::component(name), heading, typed);
    afterEventWhenReadable(this, [this] { load(); });
    return;
  }
  const QJsonObject command = cellCommand(row, target, typed);
  const bool project = projectScope();
  // The model command refreshes the window: not while the table is still
  // handling its edit.
  afterEventWhenIdle(*m_host, this, [this, command, project, design, name, heading, typed] {
    QString error;
    bool done = false;
    if (project && m_project->run) {
      QJsonArray commands;
      commands.append(command);
      done = m_project->run(design, commands, tr("Set %1 of %2").arg(heading, name), error);
    } else {
      done = m_host->runModelCommand(command);
      if (!done) {
        error = m_host->lastCancelled() ? tr("Canceled.") : mitcad::modelMessage(m_host->lastError());
      }
    }
    if (done) {
      m_partsNote->clear();
      m_partsNote->setVisible(false);
      qInfo().noquote() << QStringLiteral("Build BOM cell set: %1%2 %3: %4")
                               .arg(project ? logname::design(design) + QLatin1Char('/') : QString(),
                                    logname::component(name), heading, typed);
      if (heading == QObject::tr("Part Number")) {
        readNumbering();
      }
    } else {
      m_partsNote->setText(QStringLiteral("%1: %2").arg(heading, error));
      m_partsNote->setVisible(true);
      qInfo().noquote() << QStringLiteral("Build BOM cell refused: %1 %2: %3: %4")
                               .arg(logname::component(name), heading, typed, logname::text(error));
    }
    load();
  });
}

void BuildListsDialog::assignMissingNumbers() {
  if (m_host == nullptr || !m_project || !m_project->reserve) {
    return;
  }
  readNumbering();
  if (!m_numbering.value(QStringLiteral("numbering")).isObject()) {
    m_partsNote->setText(tr("The project does not number its parts: turn Part Numbering on in Project Settings."));
    m_partsNote->setVisible(true);
    return;
  }
  const QString current = m_project->currentPath;
  // Every row of the scope shown, whatever its filters: the list as it is
  // shown may leave rows out.
  const QVector<MissingNumber> missing = missingNumbers(m_partRows, current);
  if (missing.isEmpty()) {
    m_partsNote->setText(tr("Every part listed has a part number."));
    m_partsNote->setVisible(true);
    qInfo().noquote() << QStringLiteral("Build BOM assign: nothing to number");
    return;
  }
  QStringList used;
  for (const NumberUse& use : std::as_const(m_uses)) {
    if (!use.number.isEmpty()) {
      used << use.number;
    }
  }
  const bool project = projectScope();
  afterEventWhenIdle(*m_host, this, [this, missing, used, project, current] {
    QString error;
    QStringList numbers;
    const int wanted = newNumberCount(missing);
    if (wanted > 0) {
      numbers = m_project->reserve(wanted, used, error);
    }
    if (numbers.size() != wanted) {
      m_partsNote->setText(tr("No part numbers were assigned: %1").arg(error));
      m_partsNote->setVisible(true);
      qInfo().noquote() << QStringLiteral("Build BOM assign refused: %1").arg(logname::text(error));
      return;
    }
    QStringList failed;
    int assigned = 0;
    for (const auto& [design, commands] : assignCommands(missing, numbers)) {
      QString why;
      bool done = false;
      if (project && m_project->run) {
        done = m_project->run(design, commands, tr("Assign Part Numbers"), why);
      } else if (design == current || current.isEmpty()) {
        done = m_host->runNamedModelCommands(commands, tr("Assign Part Numbers"));
        if (!done) {
          why = mitcad::modelMessage(m_host->lastError());
        }
      }
      // Equal library parts are one part with one number.
      const auto parts = std::count_if(missing.cbegin(), missing.cend(),
                                       [&path = design](const MissingNumber& part) { return part.design == path; });
      if (done) {
        assigned += static_cast<int>(parts);
      } else {
        failed << why;
      }
      qInfo().noquote() << QStringLiteral("Build BOM assign: %1: %2 number(s)%3")
                               .arg(design.isEmpty() ? QStringLiteral("this design") : logname::design(design))
                               .arg(parts)
                               .arg(done ? QString() : QStringLiteral(" refused: ") + logname::text(why));
    }
    QStringList note;
    note << tr("%n part number(s) assigned.", nullptr, assigned);
    note << failed;
    m_partsNote->setText(note.join(QLatin1Char(' ')));
    m_partsNote->setVisible(true);
    readNumbering();
    load();
  });
}

bool BuildListsDialog::ownPurchased(const QJsonObject& row) const {
  return m_host != nullptr && ownPurchasedRow(row, m_root, m_ownNames, m_project ? m_project->currentPath : QString());
}

QString BuildListsDialog::componentNameOf(const QJsonValue& component) const {
  for (const QJsonObject& row : m_partRows) {
    if (!row.value(QStringLiteral("purchased")).toBool() && row.value(QStringLiteral("component")) == component) {
      return text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
    }
  }
  return QString();
}

void BuildListsDialog::markPurchasedCell(QTableWidgetItem* item, const QJsonObject& row, const QString& heading) {
  const QString field = purchasedCellField(row, heading);
  const auto addTip = [item](const QString& why) {
    item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
  };
  if (!ownPurchased(row)) {
    // Another design's item: read-only, saying where it comes from (as a
    // library's values say it).
    item->setFlags(item->flags() & ~Qt::ItemIsEditable);
    if (field.isEmpty() && heading != QObject::tr("Component")) {
      return;
    }
    const QString design = text(row, "design_path");
    const QString current = m_project ? m_project->currentPath : QString();
    const QString component = componentNameOf(row.value(QStringLiteral("component")));
    if (!design.isEmpty() && design != current) {
      addTip(tr("A purchased item of the design %1: open that design to change it").arg(text(row, "design")));
    } else if (!component.isEmpty()) {
      addTip(tr("A purchased item of %1, from the design it was inserted from: change it there").arg(component));
    } else {
      addTip(tr("A purchased item of an inserted design: change it in that design"));
    }
    return;
  }
  if (field.isEmpty()) {
    item->setFlags(item->flags() & ~Qt::ItemIsEditable);
    if (heading == QObject::tr("Component")) {
      addTip(tr("An item cut to a length: rename it with Edit Purchased Item… in its menu"));
    }
    return;
  }
  item->setFlags(item->flags() | Qt::ItemIsEditable);
  item->setData(Qt::UserRole, item->text());
  // A quantity written as an expression: what is typed replaces it.
  if (field == QStringLiteral("quantity")) {
    const PurchasedItemFields own = purchasedItemFields(purchasedItemNamed(m_ownItems, text(row, "purchased_item")));
    if (!own.quantity.isEmpty() && own.quantity.trimmed() != item->text().trimmed()) {
      addTip(tr("Quantity as written: %1").arg(own.quantity));
    }
  }
}

void BuildListsDialog::purchasedCellChanged(QTableWidgetItem* item, const QJsonObject& row, const QString& heading) {
  const QString field = purchasedCellField(row, heading);
  if (field.isEmpty() || !ownPurchased(row)) {
    return;
  }
  const QString typed = item->text().trimmed();
  if (typed == item->data(Qt::UserRole).toString().trimmed()) {
    return;
  }
  const QJsonObject command = purchasedCellCommand(row, field, typed);
  const QString name = text(row, "purchased_item");
  // The model command refreshes the window: not while the table is still
  // handling its edit.
  afterEventWhenIdle(*m_host, this, [this, command, name, heading, typed] {
    if (m_host->runModelCommand(command)) {
      m_partsNote->clear();
      m_partsNote->setVisible(false);
      qInfo().noquote() << QStringLiteral("Build BOM purchased item set: %1 %2: %3")
                               .arg(logname::component(name), heading, typed);
    } else {
      const QString error = m_host->lastCancelled() ? tr("Canceled.") : mitcad::modelMessage(m_host->lastError());
      m_partsNote->setText(QStringLiteral("%1: %2").arg(heading, error));
      m_partsNote->setVisible(true);
      qInfo().noquote() << QStringLiteral("Build BOM cell refused: %1 %2: %3: %4")
                               .arg(logname::component(name), heading, typed, logname::text(error));
    }
    load();
  });
}

void BuildListsDialog::addPurchasedRow() {
  if (m_host == nullptr) {
    return;
  }
  if (build::addPurchasedItem(*m_host, this)) {
    load();
  }
}

void BuildListsDialog::editPurchasedRow(const QString& designation) {
  if (m_host != nullptr && build::editPurchasedItem(*m_host, this, designation)) {
    load();
  }
}

void BuildListsDialog::removePurchasedRow(const QString& designation) {
  if (m_host == nullptr) {
    return;
  }
  afterEventWhenIdle(*m_host, this, [this, designation] {
    if (build::removePurchasedItem(*m_host, designation)) {
      m_partsNote->clear();
      m_partsNote->setVisible(false);
      qInfo().noquote() << QStringLiteral("Build BOM purchased item removed: %1").arg(designation);
    } else {
      m_partsNote->setText(mitcad::modelMessage(m_host->lastError()));
      m_partsNote->setVisible(true);
    }
    load();
  });
}

void BuildListsDialog::partsMenu(const QPoint& at) {
  if (m_host == nullptr) {
    return;
  }
  const int listed = listedRow(m_partsTable->rowAt(at.y()));
  const QJsonObject row = m_partRows.value(listed);
  const QString designation = text(row, "purchased_item");
  QMenu menu(this);
  QAction* edit = nullptr;
  QAction* remove = nullptr;
  if (listed >= 0 && !designation.isEmpty()) {
    edit = menu.addAction(tr("Edit Purchased Item…"));
    remove = menu.addAction(tr("Remove Purchased Item"));
    // An inserted design's item is changed in that design.
    if (!ownPurchased(row)) {
      edit->setEnabled(false);
      remove->setEnabled(false);
    }
    menu.addSeparator();
  }
  QAction* add = menu.addAction(tr("Add Purchased Item…"));
  qInfo().noquote() << QStringLiteral("Build BOM menu: %1").arg(designation.isEmpty() ? QStringLiteral("(no item)")
                                                                                      : designation);
  QAction* chosen = execMenu(&menu, m_partsTable->viewport()->mapToGlobal(at));
  if (chosen == nullptr || menuReleased(&menu)) {
    return;
  }
  // The dialog or the command after the menu's own event is over.
  if (chosen == add) {
    afterEventWhenReadable(this, [this] { addPurchasedRow(); });
  } else if (chosen == edit) {
    afterEventWhenReadable(this, [this, designation] { editPurchasedRow(designation); });
  } else if (chosen == remove) {
    removePurchasedRow(designation);
  }
}

void BuildListsDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
}

void BuildListsDialog::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr || !m_columns->isVisible()) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const QPoint at = m_columns->mapToGlobal(m_columns->rect().center()) - origin;
  QStringList lines{QStringLiteral("Parts list columns at %1,%2").arg(at.x()).arg(at.y())};
  // The cells that can be set (mitcad#3538), each by its row's name (its
  // design's first in the Project scope) and its column, where a double
  // click edits it; those in sight only.
  if (m_host != nullptr && !m_parts.isEmpty()) {
    const QRect viewport = m_partsTable->viewport()->rect();
    const ListTable& list = m_parts.first();
    for (int r = 0; r < m_partsTable->rowCount(); ++r) {
      const int listed = listedRow(r);
      if (listed < 0) {
        continue;
      }
      const QJsonObject& row = m_partRows.at(listed);
      const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
      const QString design = text(row, "design").isEmpty() ? QString() : text(row, "design") + QLatin1Char('/');
      for (int c = 0; c < m_partsTable->columnCount(); ++c) {
        const QTableWidgetItem* item = m_partsTable->item(r, c);
        if (item == nullptr || !item->flags().testFlag(Qt::ItemIsEditable)) {
          continue;
        }
        const QRect cell = m_partsTable->visualItemRect(item);
        if (!viewport.contains(cell.center())) {
          continue;
        }
        const QPoint place = m_partsTable->viewport()->mapToGlobal(cell.center()) - origin;
        lines << QStringLiteral("Build BOM cell %1%2 %3 at %4,%5")
                     .arg(design, name, list.columns.value(c))
                     .arg(place.x())
                     .arg(place.y());
      }
    }
  }
  // The headers' names, where a click sorts, and their filter buttons
  // (mitcad#4627); those in sight only.
  if (!m_parts.isEmpty() && m_partsHeader != nullptr) {
    const ListTable& list = m_parts.first();
    const int width = m_partsHeader->viewport()->width();
    const int middle = m_partsHeader->viewport()->height() / 2;
    for (int c = 0; c < m_partsHeader->count() && c < list.columns.size(); ++c) {
      const int left = m_partsHeader->sectionViewportPosition(c);
      const QRect button = m_partsHeader->filterRect(c);
      const int right = button.isEmpty() ? left + m_partsHeader->sectionSize(c) : button.left();
      const int name = (left + right) / 2;
      if (name >= 0 && name < width) {
        const QPoint place = m_partsHeader->viewport()->mapToGlobal(QPoint(name, middle)) - origin;
        lines << QStringLiteral("Build BOM header %1 at %2,%3").arg(list.columns.value(c)).arg(place.x()).arg(place.y());
      }
      if (!button.isEmpty() && button.center().x() >= 0 && button.center().x() < width) {
        const QPoint place = m_partsHeader->viewport()->mapToGlobal(button.center()) - origin;
        lines << QStringLiteral("Build BOM filter button %1 at %2,%3")
                     .arg(list.columns.value(c))
                     .arg(place.x())
                     .arg(place.y());
      }
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qInfo().noquote() << line;
    }
  }
}

QVector<ListTable> BuildListsDialog::shownTables() const {
  // The cut list and the Bill of Materials carry the welds' table after
  // their own when the design has welds (mitcad#2644).
  switch (m_tabs->currentIndex()) {
  case 0:
    return m_cut + m_welds;
  case 2:
    return m_sheets;
  case 3: {
    if (!m_welds.isEmpty()) {
      return m_welds;
    }
    // No welds: the table's heading alone.
    ListTable none;
    none.heading = tr("Welds");
    none.columns.append(tr("Weld"));
    QVector<ListTable> tables;
    tables.append(none);
    return tables;
  }
  default: {
    // The Bill of Materials as shown: its rows sorted and filtered
    // (mitcad#4627); the welds' table as it is.
    QVector<ListTable> tables;
    for (int i = 0; i < m_parts.size(); ++i) {
      tables.append(i == 0 ? shownBomTable(m_parts.at(i), m_shown) : m_parts.at(i));
    }
    return tables + m_welds;
  }
  }
}

int BuildListsDialog::listedRow(int shownRow) const {
  const int listed = m_shown.rows.value(shownRow, -1);
  return listed >= 0 && listed < m_partRows.size() ? listed : -1;
}

QVector<BomColumnKind> BuildListsDialog::partKinds() const {
  QVector<BomColumnKind> kinds;
  if (m_parts.isEmpty()) {
    return kinds;
  }
  // Quantity and Mass are typed numbers, Item numbers are dotted; the rest,
  // property columns too, are text.
  const QString mass = massHeader(listMassUnit(m_units), QT_TRANSLATE_NOOP("QObject", "Mass (kg)"),
                                  QT_TRANSLATE_NOOP("QObject", "Mass (%1)"));
  for (const QString& heading : m_parts.first().columns) {
    if (heading == QObject::tr("Quantity") || heading == mass) {
      kinds.append(BomColumnKind::Number);
    } else if (heading == QObject::tr("Item")) {
      kinds.append(BomColumnKind::Outline);
    } else {
      kinds.append(BomColumnKind::Text);
    }
  }
  return kinds;
}

void BuildListsDialog::showParts(bool fit) {
  if (m_parts.isEmpty() || m_partsTable == nullptr) {
    return;
  }
  const ListTable& list = m_parts.first();
  // A sort or a filter of a column that is no longer listed goes with it.
  int sortColumn = m_sortHeading.isEmpty() ? -1 : static_cast<int>(list.columns.indexOf(m_sortHeading));
  if (sortColumn < 0) {
    m_sortHeading.clear();
    m_sortOrder = BomOrder::None;
  }
  for (auto it = m_filters.begin(); it != m_filters.end();) {
    it = list.columns.contains(it.key()) && !it.value().trimmed().isEmpty() ? std::next(it) : m_filters.erase(it);
  }
  QStringList filters;
  QVector<bool> filtered;
  for (const QString& heading : list.columns) {
    filters << m_filters.value(heading);
    filtered << m_filters.contains(heading);
  }
  // The Structured view sorts and filters within each parent.
  const bool structured = m_view->currentData().toString() == QStringLiteral("structured");
  QVector<int> levels;
  for (const QJsonObject& row : std::as_const(m_partRows)) {
    levels << (structured ? std::max(1, row.value(QStringLiteral("level")).toInt(1)) : 1);
  }
  m_shown = presentBomRows(list.rows, levels, partKinds(), sortColumn, m_sortOrder, filters);
  {
    const bool blocked = m_partsTable->blockSignals(true);
    fill(m_partsTable, shownBomTable(list, m_shown), fit);
    // A parent shown only for a row under it that matches, in gray.
    const QColor context = m_partsTable->palette().color(QPalette::PlaceholderText);
    for (int r = 0; r < m_shown.rows.size(); ++r) {
      if (!m_shown.context.value(r)) {
        continue;
      }
      for (int c = 0; c < m_partsTable->columnCount(); ++c) {
        if (QTableWidgetItem* item = m_partsTable->item(r, c); item != nullptr) {
          item->setForeground(context);
          const QString why = tr("Shown for the rows under it that match the filters");
          item->setToolTip(item->toolTip().isEmpty() ? why : item->toolTip() + QLatin1Char('\n') + why);
        }
      }
    }
    // The headers: the sort's indicator, each name's tooltip with its
    // state.
    const bool headerBlocked = m_partsHeader->blockSignals(true);
    m_partsHeader->setSortIndicator(m_sortOrder == BomOrder::None ? -1 : sortColumn,
                                    m_sortOrder == BomOrder::Descending ? Qt::DescendingOrder : Qt::AscendingOrder);
    m_partsHeader->blockSignals(headerBlocked);
    // Only the sorted column keeps room for the indicator: widen it when
    // its name would be cut.
    if (m_sortOrder != BomOrder::None && sortColumn >= 0 &&
        m_partsHeader->sectionSize(sortColumn) < m_partsHeader->sectionSizeHint(sortColumn)) {
      m_partsHeader->resizeSection(sortColumn, m_partsHeader->sectionSizeHint(sortColumn));
    }
    for (int c = 0; c < m_partsTable->columnCount(); ++c) {
      if (QTableWidgetItem* heading = m_partsTable->horizontalHeaderItem(c); heading != nullptr) {
        const BomOrder state = c == sortColumn ? m_sortOrder : BomOrder::None;
        heading->setToolTip(state == BomOrder::Ascending    ? tr("Sorted A-Z: a click sorts Z-A")
                            : state == BomOrder::Descending ? tr("Sorted Z-A: a click shows the list's own order")
                                                            : tr("Not sorted: a click sorts A-Z by this column"));
      }
    }
    m_partsHeader->setFiltered(filtered);
    m_partsTable->blockSignals(blocked);
  }
  markEditableCells();
  // How many rows the filters leave.
  const bool anyFilter = !m_filters.isEmpty();
  m_filterNote->setText(tr("Showing %1 of %n row(s)", nullptr, static_cast<int>(list.rows.size()))
                            .arg(m_shown.rows.size()));
  m_filterNote->setVisible(anyFilter);
  m_clearFilters->setVisible(anyFilter);
  // For UI tests: the sort, the filters and the rows in the order shown,
  // each by its name (its design's first in the Project scope).
  QStringList filterTexts;
  for (int c = 0; c < list.columns.size(); ++c) {
    if (!filters.at(c).isEmpty()) {
      filterTexts << QStringLiteral("%1 = %2").arg(list.columns.at(c), filters.at(c));
    }
  }
  qInfo().noquote() << QStringLiteral("Build BOM shown: %1 of %2 row(s), sort %3, filters %4")
                           .arg(m_shown.rows.size())
                           .arg(list.rows.size())
                           .arg(m_sortOrder == BomOrder::None ? QStringLiteral("none")
                                                              : QStringLiteral("%1 %2").arg(
                                                                    m_sortHeading, m_sortOrder == BomOrder::Ascending
                                                                                       ? QStringLiteral("A-Z")
                                                                                       : QStringLiteral("Z-A")),
                                filterTexts.isEmpty() ? QStringLiteral("none") : filterTexts.join(QStringLiteral("; ")));
  QStringList names;
  for (int r = 0; r < m_shown.rows.size(); ++r) {
    const QJsonObject row = m_partRows.value(listedRow(r));
    const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
    const QString design = text(row, "design").isEmpty() ? QString() : text(row, "design") + QLatin1Char('/');
    names << (m_shown.context.value(r) ? QStringLiteral("(%1%2)").arg(design, name) : design + name);
  }
  qInfo().noquote() << QStringLiteral("Build BOM order: %1").arg(names.join(QStringLiteral(", ")));
  QTimer::singleShot(0, this, &BuildListsDialog::logLayout);
}

void BuildListsDialog::sortClicked(int column) {
  if (m_parts.isEmpty()) {
    return;
  }
  const QString heading = m_parts.first().columns.value(column);
  if (heading.isEmpty()) {
    return;
  }
  // Not sorted, A-Z, Z-A, and back; another column starts at A-Z.
  m_sortOrder = heading == m_sortHeading ? nextBomOrder(m_sortOrder) : BomOrder::Ascending;
  m_sortHeading = m_sortOrder == BomOrder::None ? QString() : heading;
  showParts();
}

void BuildListsDialog::openFilter(int column) {
  if (m_parts.isEmpty() || column < 0 || column >= m_parts.first().columns.size()) {
    return;
  }
  if (m_filterPopup == nullptr) {
    // A field under the header that filters while it is typed in; Enter or
    // Esc closes it, the filter stays. A frame of this window over its
    // table, not a window of its own (mitcad#5646): this window, which is
    // modal, has the system's focus, so the field that has the window's
    // focus has the system's input method too (a Japanese one), on every
    // platform. As a popup window it had to take the focus from this modal
    // window, which it did not on Linux (mitcad#5556).
    m_filterPopup = new QFrame(this);
    m_filterPopup->setObjectName(QStringLiteral("buildPartsFilterPopup"));
    m_filterPopup->setFrameShape(QFrame::StyledPanel);
    m_filterPopup->setAutoFillBackground(true);
    m_filterPopup->hide();
    auto* popupLayout = new QHBoxLayout(m_filterPopup);
    popupLayout->setContentsMargins(4, 4, 4, 4);
    m_filterField = new QLineEdit;
    m_filterField->setObjectName(QStringLiteral("buildPartsFilter"));
    m_filterField->setClearButtonEnabled(true);
    m_filterField->setToolTip(tr("Shows the rows with this text in the column; * and ? are wildcards"));
    popupLayout->addWidget(m_filterField);
    m_filterCloser = new FilterCloser(m_filterPopup, m_filterField, [this] { closeFilter(); });
    connect(m_filterField, &QLineEdit::textChanged, this, [this](const QString& typed) {
      if (m_filterHeading.isEmpty()) {
        return;
      }
      if (typed.trimmed().isEmpty()) {
        m_filters.remove(m_filterHeading);
      } else {
        m_filters.insert(m_filterHeading, typed);
      }
      showParts();
    });
  }
  m_filterHeading = m_parts.first().columns.at(column);
  {
    const QSignalBlocker blocker(m_filterField);
    m_filterField->setText(m_filters.value(m_filterHeading));
  }
  m_filterField->setPlaceholderText(tr("Filter %1").arg(m_filterHeading));
  m_filterField->selectAll();
  // Under the column's header, at least as wide as the field needs, inside
  // the window: moved left where the column is near its right edge.
  const int left = std::max(0, m_partsHeader->sectionViewportPosition(column));
  const QPoint below = m_partsHeader->viewport()->mapTo(this, QPoint(left, m_partsHeader->viewport()->height()));
  const int fieldWidth = std::min(std::max(m_partsHeader->sectionSize(column), 240), width());
  m_filterPopup->setGeometry(std::clamp(below.x(), 0, std::max(0, width() - fieldWidth)), below.y(), fieldWidth,
                             m_filterPopup->sizeHint().height());
  if (!m_filterPopup->isVisible()) {
    qApp->installEventFilter(m_filterCloser);
  }
  m_filterPopup->show();
  m_filterPopup->raise();
  // The window's focus, and with it the system's input method (a Japanese
  // one, mitcad#5556), is the field's.
  m_filterField->setFocus(Qt::PopupFocusReason);
  qInfo().noquote() << QStringLiteral("Build BOM filter opened: %1").arg(m_filterHeading);
}

void BuildListsDialog::closeFilter() {
  if (m_filterPopup == nullptr || !m_filterPopup->isVisible()) {
    return;
  }
  qApp->removeEventFilter(m_filterCloser);
  // The table has the keyboard again, as before the field opened; hidden
  // with the focus, the field would give it to the next control instead.
  if (m_filterPopup->isAncestorOf(QApplication::focusWidget())) {
    m_partsTable->setFocus(Qt::PopupFocusReason);
  }
  m_filterPopup->hide();
  qInfo().noquote() << QStringLiteral("Build BOM filter closed: %1").arg(m_filterHeading);
}

void BuildListsDialog::clearFilters() {
  m_filters.clear();
  closeFilter();
  qInfo().noquote() << QStringLiteral("Build BOM filters cleared");
  showParts();
}

QString BuildListsDialog::shownTitle() const {
  switch (m_tabs->currentIndex()) {
  case 0:
    return tr("Cut List");
  case 2:
    return tr("Sheet Parts");
  case 3:
    return tr("Welds");
  default:
    return tr("Bill of Materials");
  }
}

void BuildListsDialog::loadCutSheets() {
  const QString chosen = m_cutSheet->currentData().toString();
  m_cutSheet->clear();
  m_cutSheet->addItem(tr("New Cut Sheet"), QString());
  QJsonArray drawings;
  try {
    drawings = m_model.queryArray(QStringLiteral("drawings"));
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Cut sheets not read: %1").arg(logname::text(errorText(error)));
  }
  for (const QJsonValue& value : drawings) {
    const QJsonObject drawing = value.toObject();
    // A saw plan lays its own sheets out: no parts are put on it.
    if (text(drawing, "kind") == QStringLiteral("cut_sheet") && !drawing.value(QStringLiteral("saw_plan")).toBool()) {
      m_cutSheet->addItem(text(drawing, "name"), drawing.value(QStringLiteral("drawing")).toVariant().toString());
    }
  }
  const int at = m_cutSheet->findData(chosen);
  m_cutSheet->setCurrentIndex(at < 0 ? 0 : at);
}

void BuildListsDialog::addShopDrawings() {
  auto* host = dynamic_cast<DocumentHost*>(parentWidget());
  if (host == nullptr) {
    return;
  }
  QJsonObject result;
  if (!host->runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_shop_drawings")}}, &result)) {
    m_shopNote->setText(host->lastError());
    qWarning().noquote() << QStringLiteral("Shop drawings not made: %1").arg(logname::text(host->lastError()));
    return;
  }
  const int sheets = result.value(QStringLiteral("sheets")).toArray().size();
  m_shopNote->setText(tr("%1: %n sheet(s), one for each part", nullptr, sheets)
                          .arg(result.value(QStringLiteral("name")).toString()));
  qInfo().noquote() << QStringLiteral("Shop drawings %1: %2 sheet(s)")
                           .arg(result.value(QStringLiteral("name")).toString())
                           .arg(sheets);
}

void BuildListsDialog::addToCutSheet() {
  // Each part that can be developed, as many times as the design has it.
  QJsonArray bodies;
  int count = 0;
  for (const QJsonValue& value : std::as_const(m_sheetRows)) {
    const QJsonObject row = value.toObject();
    const int quantity = row.value(QStringLiteral("quantity")).toInt();
    if (!text(row, "problem").isEmpty() || quantity <= 0) {
      continue;
    }
    QJsonObject body;
    body.insert(QStringLiteral("body"), text(row, "body"));
    body.insert(QStringLiteral("count"), quantity);
    bodies.append(body);
    count += quantity;
  }
  if (bodies.isEmpty()) {
    m_sheetNote->setText(tr("No sheet part's Flat Pattern can be developed"));
    qInfo().noquote() << QStringLiteral("Sheet metal parts not added: none can be developed");
    return;
  }
  auto* host = dynamic_cast<DocumentHost*>(parentWidget());
  if (host == nullptr) {
    return;
  }
  const QString drawing = m_cutSheet->currentData().toString();
  QJsonObject command{{QStringLiteral("flat"), true}, {QStringLiteral("bodies"), bodies}};
  if (drawing.isEmpty()) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("add_cut_sheet"));
  } else {
    command.insert(QStringLiteral("cmd"), QStringLiteral("add_cut_sheet_parts"));
    command.insert(QStringLiteral("drawing"), drawing);
  }
  QJsonObject result;
  if (!host->runModelCommand(command, &result)) {
    m_sheetNote->setText(host->lastError());
    qWarning().noquote() << QStringLiteral("Sheet metal parts not added: %1").arg(logname::text(host->lastError()));
    return;
  }
  const QString uid = result.value(QStringLiteral("drawing")).toVariant().toString();
  loadCutSheets();
  const int at = m_cutSheet->findData(uid);
  if (at >= 0) {
    m_cutSheet->setCurrentIndex(at);
  }
  const QString name = m_cutSheet->currentText();
  const int warnings = static_cast<int>(result.value(QStringLiteral("warnings")).toArray().size());
  m_sheetNote->setText(warnings == 0 ? tr("%n Flat Pattern(s) added to %1", nullptr, count).arg(name)
                                     : tr("%n Flat Pattern(s) added to %1, with warnings", nullptr, count).arg(name));
  qInfo().noquote() << QStringLiteral("Sheet metal parts added to %1: %2 part(s), %3 warning(s)")
                           .arg(name)
                           .arg(count)
                           .arg(warnings);
}

void BuildListsDialog::copyCsv() {
  const QString csv = csvOf(shownTables());
  QApplication::clipboard()->setText(csv);
  const QStringList lines = logLines(csv);
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Build list CSV: %1").arg(line);
  }
  qInfo().noquote() << QStringLiteral("Build list copied as CSV: %1 line(s)").arg(lines.size());
}

void BuildListsDialog::copyText() {
  const QString text = textTableOf(shownTables());
  QApplication::clipboard()->setText(text);
  const QStringList lines = logLines(text);
  for (const QString& line : lines) {
    qInfo().noquote() << QStringLiteral("Build list text: %1").arg(line);
  }
  qInfo().noquote() << QStringLiteral("Build list copied as text: %1 line(s)").arg(lines.size());
}

void BuildListsDialog::print() {
  const QString name = m_design.isEmpty() ? tr("Untitled") : m_design;
  const QString title = shownTitle();
  const QString subtitle = tr("%1, %2").arg(name, QDate::currentDate().toString(Qt::ISODate));
  // The PDF's paper and margins to start with; the dialog may change them.
  // Found without freezing the window (mitcad#1591).
  const std::unique_ptr<QPrinter> made = printing::newPrinter(this);
  QPrinter& printer = *made;
  printer.setDocName(QStringLiteral("%1 %2").arg(name, title));
  printer.setCreator(QStringLiteral("MitCad"));
  printer.setPageLayout(listPageLayout());
  if (!printing::askPrinter(printer, this, 0)) {
    return;
  }
  const int pages = paintListPages(printer, title, subtitle, shownTables());
  if (pages < 0) {
    const QString error = tr("Could not print to %1.").arg(printing::printerTarget(printer));
    qWarning().noquote() << QStringLiteral("Build list not printed: %1").arg(logname::text(error));
    sheetWarning(this, tr("Print"), error);
    return;
  }
  qInfo().noquote() << QStringLiteral("Printed %1: %2 page(s) to %3").arg(title).arg(pages).arg(printing::printerTarget(printer));
}

void BuildListsDialog::saveCsv() {
  saveList(tr("Save List as CSV"), QStringLiteral(".csv"), tr("CSV files (*.csv)"), tr("Save as CSV"),
           QStringLiteral("CSV"), csvOf(shownTables()));
}

void BuildListsDialog::saveText() {
  saveList(tr("Save List as Text"), QStringLiteral(".txt"), tr("Text files (*.txt)"), tr("Save as Text"),
           QStringLiteral("text"), textTableOf(shownTables()));
}

QJsonArray BuildListsDialog::orderRows() const {
  QJsonArray rows;
  for (int r = 0; r < m_shown.rows.size(); ++r) {
    const int listed = listedRow(r);
    // Not a parent shown only for a row under it.
    if (listed >= 0 && !m_shown.context.value(r)) {
      rows.append(m_partRows.at(listed));
    }
  }
  return rows;
}

void BuildListsDialog::showOrderList() {
  OrderListDialog::Choose choose;
  if (m_host != nullptr) {
    choose = [this](const QJsonArray& choices, const QString& partNumber) { chooseArticle(choices, partNumber); };
  }
  OrderListDialog dialog(orderRows(), m_design, exportFolder(), choose, this);
  m_orderList = &dialog;
  prepareModal(&dialog);
  execDialog(&dialog);
  m_orderList = nullptr;
}

void BuildListsDialog::chooseArticle(const QJsonArray& choices, const QString& partNumber) {
  const QVector<QPair<QString, QJsonArray>> designs = orderChoiceCommands(choices, partNumber);
  const bool project = projectScope();
  const QString label = partNumber.isEmpty() ? tr("Clear Article to Order") : tr("Choose Article to Order");
  // The model command refreshes the window: not while the drop-down is
  // still handling its choice.
  afterEventWhenIdle(*m_host, this, [this, designs, project, label, partNumber] {
    QString error;
    for (const auto& [design, commands] : designs) {
      bool done = false;
      if (project && m_project->run) {
        done = m_project->run(design, commands, label, error);
      } else {
        done = m_host->runNamedModelCommands(commands, label);
        if (!done) {
          error = m_host->lastCancelled() ? tr("Canceled.") : mitcad::modelMessage(m_host->lastError());
        }
      }
      if (!done) {
        break;
      }
      qInfo().noquote() << QStringLiteral("Order list article %1: %2 part(s)%3")
                               .arg(partNumber.isEmpty() ? QStringLiteral("cleared")
                                                         : QStringLiteral("chosen [%1]").arg(partNumber),
                                    QString::number(commands.size()),
                                    design.isEmpty() ? QString() : QStringLiteral(" in ") + logname::design(design));
    }
    load(); // the order list follows
    if (!error.isEmpty() && m_orderList) {
      m_orderList->showProblem(error);
    }
  });
}

QString BuildListsDialog::exportFolder() const {
  const auto* host = dynamic_cast<const DocumentHost*>(parentWidget());
  const QString folder = host != nullptr ? host->documentFolder() : QString();
  return folder.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation) : folder;
}

bool BuildListsDialog::saveList(const QString& caption, const QString& extension, const QString& filter,
                                const QString& errorTitle, const QString& what, const QString& contents) {
  const QString name = m_design.isEmpty() ? tr("Untitled") : QFileInfo(m_design).completeBaseName();
  const QString folder = dialogStartFolder(DialogGroup::Export, exportFolder());
  const QString path = dialogSaveFileName(this, caption, QDir(folder).filePath(name + extension), filter);
  if (path.isEmpty()) {
    return false;
  }
  QSaveFile file(path);
  const QByteArray bytes = contents.toUtf8();
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("Build list %1 not written: %2").arg(what, file.errorString());
    sheetCritical(this, errorTitle, file.errorString());
    return false;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  qInfo().noquote() << QStringLiteral("Build list saved as %1: %2").arg(what, QDir::toNativeSeparators(path));
  return true;
}

void BuildListsDialog::savePdf() {
  const int tab = m_tabs->currentIndex();
  const QString what = tab == 0   ? tr("cut list")
                       : tab == 2 ? tr("sheet parts")
                       : tab == 3 ? tr("welds")
                                  : tr("bill of materials");
  const QString name = m_design.isEmpty() ? tr("Untitled") : m_design;
  // The Export group's folder (mitcad#498), else the design's, else Documents.
  const auto* host = dynamic_cast<const DocumentHost*>(parentWidget());
  QString folder = host != nullptr ? host->documentFolder() : QString();
  if (folder.isEmpty()) {
    folder = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  }
  const QString suggested = QDir(dialogStartFolder(DialogGroup::Export, folder))
                                .filePath(QStringLiteral("%1 %2.pdf").arg(QFileInfo(name).completeBaseName(), what));
  const QString caption = tab == 0   ? tr("Save Cut List as PDF")
                          : tab == 2 ? tr("Save Sheet Parts as PDF")
                          : tab == 3 ? tr("Save Welds as PDF")
                                     : tr("Save Bill of Materials as PDF");
  const QString path = dialogSaveFileName(this, caption, suggested, tr("PDF documents (*.pdf)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  const QString title = shownTitle();
  const QString subtitle = tr("%1, %2").arg(name, QDate::currentDate().toString(Qt::ISODate));
  QString error;
  if (!writeListPdf(path, title, subtitle, shownTables(), error)) {
    qWarning().noquote() << QStringLiteral("Build list PDF not written: %1").arg(logname::text(error));
    sheetWarning(this, tr("Save as PDF"), error);
    return;
  }
  qInfo().noquote() << QStringLiteral("Build list PDF written: %1 (%2 bytes; %3 of %4, %5)")
                           .arg(path)
                           .arg(QFileInfo(path).size())
                           .arg(title, name, QDate::currentDate().toString(Qt::ISODate));
}

} // namespace mitcad::build
