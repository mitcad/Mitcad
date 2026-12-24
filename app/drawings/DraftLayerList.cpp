// SPDX-License-Identifier: MIT
// The 2D drafting layer list (mitcad#4743): see DraftLayerList.hpp.
#include "DraftLayerList.hpp"

#include <QAbstractItemView>
#include <QCoreApplication>
#include <QFont>
#include <QHeaderView>
#include <QJsonObject>
#include <QPainter>
#include <QPixmap>
#include <QStringList>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QTreeWidgetItem>

#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {
namespace {

// The handle each row keeps.
constexpr int kHandleRole = Qt::UserRole;
// The name each row keeps, as the model has it: an edit in place changes
// the shown text first (mitcad#5311).
constexpr int kNameRole = Qt::UserRole + 1;
// A toggle's state, in the full form and the compact one alike.
constexpr int kStateRole = Qt::UserRole + 2;

// The compact form's icon of a state (mitcad#5543): On the eye (the
// ribbon's Turn Layer Off draws it off), Freeze the snowflake or the
// sun, Lock the closed or the open padlock, VP Freeze the snowflake.
QString stateIconName(int column, bool on) {
  switch (column) {
  case DraftLayerList::OnColumn:
    return on ? QStringLiteral("eye") : QStringLiteral("eye-off");
  case DraftLayerList::FreezeColumn:
  case DraftLayerList::ViewportFreezeColumn:
    return on ? QStringLiteral("layer-state-frozen") : QStringLiteral("layer-state-thawed");
  case DraftLayerList::LockColumn:
    return on ? QStringLiteral("layer-state-locked") : QStringLiteral("layer-state-unlocked");
  case DraftLayerList::CurrentColumn:
    return on ? QStringLiteral("layer-current") : QString();
  default:
    break;
  }
  return QString();
}

// What a compact state cell says on hover: the state and what a click does.
QString stateToolTip(int column, bool on) {
  switch (column) {
  case DraftLayerList::OnColumn:
    return on ? DraftLayerList::tr("On: click to turn the layer off")
              : DraftLayerList::tr("Off: click to turn the layer on");
  case DraftLayerList::FreezeColumn:
    return on ? DraftLayerList::tr("Frozen: click to thaw the layer")
              : DraftLayerList::tr("Thawed: click to freeze the layer");
  case DraftLayerList::LockColumn:
    return on ? DraftLayerList::tr("Locked: click to unlock the layer")
              : DraftLayerList::tr("Unlocked: click to lock the layer");
  case DraftLayerList::ViewportFreezeColumn:
    return on ? DraftLayerList::tr("Frozen in this viewport: click to thaw it here")
              : DraftLayerList::tr("Thawed in this viewport: click to freeze it here");
  case DraftLayerList::CurrentColumn:
    return on ? DraftLayerList::tr("The current layer: new entities are drawn on it")
              : DraftLayerList::tr("Click to make the layer current");
  default:
    break;
  }
  return QString();
}

// The gap between the pictures of draftLayerStatesIcon.
constexpr int kStatesGap = 2;

} // namespace

QSize draftLayerStatesIconSize(int side) { return QSize(4 * side + 3 * kStatesGap, side); }

QIcon draftLayerStatesIcon(const QJsonObject& layer, int side, const QColor& edge) {
  const QSize size = draftLayerStatesIconSize(side);
  QPixmap pixmap(size);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  int x = 0;
  const auto state = [&painter, &x, side](int column, bool on) {
    painter.drawPixmap(x, 0, themeIcon(stateIconName(column, on)).pixmap(side, side));
    x += side + kStatesGap;
  };
  state(DraftLayerList::OnColumn, layer.value(QStringLiteral("on")).toBool(true));
  state(DraftLayerList::FreezeColumn, layer.value(QStringLiteral("frozen")).toBool());
  state(DraftLayerList::LockColumn, layer.value(QStringLiteral("locked")).toBool());
  const QColor fill(layer.value(QStringLiteral("rgb")).toString());
  if (fill.isValid()) {
    const int inset = side / 8;
    painter.fillRect(x + inset, inset, side - 2 * inset, side - 2 * inset, fill);
    painter.setPen(edge);
    painter.drawRect(x + inset, inset, side - 2 * inset - 1, side - 2 * inset - 1);
  }
  painter.end();
  return QIcon(pixmap);
}

QString draftColorName(const QJsonValue& color) {
  if (color.isString()) {
    return color.toString();
  }
  const int index = color.toInt(-1);
  switch (index) {
  case 256:
    return DraftLayerList::tr("ByLayer");
  case 0:
    return DraftLayerList::tr("ByBlock");
  case 1:
    return DraftLayerList::tr("Red");
  case 2:
    return DraftLayerList::tr("Yellow");
  case 3:
    return DraftLayerList::tr("Green");
  case 4:
    return DraftLayerList::tr("Cyan");
  case 5:
    return DraftLayerList::tr("Blue");
  case 6:
    return DraftLayerList::tr("Magenta");
  case 7:
    return DraftLayerList::tr("White");
  case 8:
    return DraftLayerList::tr("Gray");
  default:
    break;
  }
  return index > 0 && index < 256 ? DraftLayerList::tr("Color %1").arg(index) : QString();
}

QString draftLineweightName(int weight) {
  switch (weight) {
  case -1:
    return DraftLayerList::tr("ByLayer");
  case -2:
    return DraftLayerList::tr("ByBlock");
  case -3:
    return DraftLayerList::tr("Default");
  default:
    break;
  }
  return DraftLayerList::tr("%1\u00a0mm").arg(QString::number(weight / 100.0, 'f', 2));
}

QString draftLinetypeName(const QString& name) {
  if (name.compare(QStringLiteral("ByLayer"), Qt::CaseInsensitive) == 0) {
    return DraftLayerList::tr("ByLayer");
  }
  if (name.compare(QStringLiteral("ByBlock"), Qt::CaseInsensitive) == 0) {
    return DraftLayerList::tr("ByBlock");
  }
  return name;
}

QIcon draftSwatch(const QString& rgb, int side, const QColor& edge) {
  const QColor fill(rgb);
  if (!fill.isValid() || side <= 0) {
    return QIcon();
  }
  QPixmap pixmap(side, side);
  pixmap.fill(fill);
  QPainter painter(&pixmap);
  painter.setPen(edge);
  painter.drawRect(0, 0, side - 1, side - 1);
  painter.end();
  return QIcon(pixmap);
}

DraftLayerList::DraftLayerList(QWidget* parent) : QTreeWidget(parent) {
  setColumnCount(ColumnCount);
  setHeaderLabels({tr("Name"), tr("Current"), tr("On"), tr("Freeze"), tr("Lock"), tr("Color"), tr("Line Type"),
                   tr("Line Weight"), tr("Transparency"), tr("Plot"), tr("Plot Style"), tr("VP Freeze")});
  setRootIsDecorated(false);
  panel::setCompactIndentation(this, panel::Indent::Flat);
  setSelectionMode(QAbstractItemView::SingleSelection);
  setSelectionBehavior(QAbstractItemView::SelectRows);
  // A name is edited by a double-click on it or F2, not by a click that
  // selects its row.
  setEditTriggers(QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed);
  setUniformRowHeights(true);
  // Every cell painted as on an unselected row, over the row's band
  // (drawRow).
  setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
  header()->setStretchLastSection(false);
  header()->setSectionResizeMode(QHeaderView::ResizeToContents);
  setColumnHidden(PlotStyleColumn, true);
  setColumnHidden(ViewportFreezeColumn, true);
  connect(this, &QTreeWidget::itemClicked, this, [this](QTreeWidgetItem* item, int column) {
    clickCell(indexOfTopLevelItem(item), column);
  });
  connect(this, &QTreeWidget::itemChanged, this, [this](QTreeWidgetItem* item, int column) {
    if (m_filling || column != NameColumn) {
      return;
    }
    const QString name = item->text(NameColumn).trimmed();
    if (!name.isEmpty()) {
      emit renamed(item->data(NameColumn, kNameRole).toString(), name);
    }
  });
}

QString DraftLayerList::toggleKey(int column) {
  switch (column) {
  case OnColumn:
    return QStringLiteral("on");
  case FreezeColumn:
    return QStringLiteral("frozen");
  case LockColumn:
    return QStringLiteral("locked");
  case PlotColumn:
    return QStringLiteral("plot");
  case ViewportFreezeColumn:
    return QStringLiteral("viewport_frozen");
  default:
    break;
  }
  return QString();
}

void DraftLayerList::setCompact(bool compact) {
  m_compact = compact;
  // No header: each state's icon and tooltip say what it is.
  setHeaderHidden(compact);
  setHorizontalScrollBarPolicy(compact ? Qt::ScrollBarAlwaysOff : Qt::ScrollBarAsNeeded);
  setTextElideMode(Qt::ElideRight);
  if (compact) {
    layOutCompact();
  } else {
    header()->setSectionResizeMode(QHeaderView::ResizeToContents);
    header()->moveSection(header()->visualIndex(NameColumn), 0);
    for (int column = CurrentColumn; column < ViewportFreezeColumn; ++column) {
      setColumnHidden(column, column == PlotStyleColumn);
    }
  }
}

void DraftLayerList::layOutCompact() {
  // The name last, taking what the icons leave; the icons' cells fixed.
  const int side = style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, this);
  const int cell = side + 10;
  header()->setMinimumSectionSize(cell);
  for (int column = 0; column < ColumnCount; ++column) {
    const bool shown = column == NameColumn || column == CurrentColumn || column == OnColumn ||
                       column == FreezeColumn || column == LockColumn ||
                       (column == ViewportFreezeColumn && !isColumnHidden(ViewportFreezeColumn));
    setColumnHidden(column, !shown);
    if (column == NameColumn) {
      header()->setSectionResizeMode(column, QHeaderView::Stretch);
      continue;
    }
    header()->setSectionResizeMode(column, QHeaderView::Fixed);
    header()->resizeSection(column, cell);
  }
  header()->moveSection(header()->visualIndex(NameColumn), ColumnCount - 1);
}

bool DraftLayerList::stateOf(int row, int column) const {
  const QTreeWidgetItem* item = topLevelItem(row);
  return item != nullptr && item->data(column, kStateRole).toBool();
}

void DraftLayerList::setLayers(const QJsonArray& layers, bool viewport, bool namedStyles) {
  const QString selected = selectedHandle();
  m_filling = true;
  clear();
  setColumnHidden(PlotStyleColumn, !namedStyles || m_compact);
  setColumnHidden(ViewportFreezeColumn, !viewport);
  if (m_compact) {
    layOutCompact();
  } else {
    // A viewport's list is about its VP Freeze column: it follows the
    // names, so that the names stay beside it (mitcad#5347).
    const int at = header()->visualIndex(ViewportFreezeColumn);
    const int wanted = viewport ? 1 : ViewportFreezeColumn;
    if (at != wanted) {
      header()->moveSection(at, wanted);
    }
  }
  const int side = style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, this);
  const QColor edge = palette().color(QPalette::Text);
  for (const QJsonValue& value : layers) {
    const QJsonObject layer = value.toObject();
    auto* item = new QTreeWidgetItem(this);
    const QString handle = layer.value(QStringLiteral("handle")).toString();
    const QString name = layer.value(QStringLiteral("name")).toString();
    item->setText(NameColumn, name);
    item->setData(NameColumn, kHandleRole, handle);
    item->setData(NameColumn, kNameRole, name);
    const QString description = layer.value(QStringLiteral("description")).toString();
    const bool isCurrent = layer.value(QStringLiteral("current")).toBool();
    if (m_compact) {
      // Its whole name on hover (the cell elides it), its description
      // under it; the current layer's name in bold beside its mark.
      item->setToolTip(NameColumn, description.isEmpty() ? name : QStringLiteral("%1\n%2").arg(name, description));
      item->setIcon(NameColumn, draftSwatch(layer.value(QStringLiteral("rgb")).toString(), side, edge));
      if (isCurrent) {
        QFont bold = item->font(NameColumn);
        bold.setBold(true);
        item->setFont(NameColumn, bold);
      }
    } else {
      item->setToolTip(NameColumn, description);
    }
    // The states drawn as check boxes that a click on the cell turns
    // (clickCell), not Qt's own toggle: a click on the box toggles once;
    // in the compact form as icons (mitcad#5543).
    const bool compact = m_compact;
    const auto state = [item, compact](int column, bool on) {
      item->setData(column, kStateRole, on);
      if (compact) {
        const QString icon = stateIconName(column, on);
        item->setIcon(column, icon.isEmpty() ? QIcon() : themeIcon(icon));
        item->setToolTip(column, stateToolTip(column, on));
      } else {
        item->setData(column, Qt::CheckStateRole, on ? Qt::Checked : Qt::Unchecked);
      }
    };
    state(CurrentColumn, isCurrent);
    state(OnColumn, layer.value(QStringLiteral("on")).toBool());
    state(FreezeColumn, layer.value(QStringLiteral("frozen")).toBool());
    state(LockColumn, layer.value(QStringLiteral("locked")).toBool());
    state(PlotColumn, layer.value(QStringLiteral("plot")).toBool());
    if (viewport) {
      state(ViewportFreezeColumn, layer.value(QStringLiteral("viewport_frozen")).toBool());
    }
    item->setText(ColorColumn, draftColorName(layer.value(QStringLiteral("color"))));
    item->setIcon(ColorColumn, draftSwatch(layer.value(QStringLiteral("rgb")).toString(), side, edge));
    item->setText(LinetypeColumn, draftLinetypeName(layer.value(QStringLiteral("linetype")).toString()));
    item->setText(LineweightColumn, draftLineweightName(layer.value(QStringLiteral("lineweight")).toInt(-3)));
    // Its transparency in percent (mitcad#5224), 0 opaque.
    item->setText(TransparencyColumn, QString::number(layer.value(QStringLiteral("transparency")).toInt(0)));
    if (namedStyles) {
      // A layer without a plot style of its own plots with Normal.
      const QString style = layer.value(QStringLiteral("plot_style")).toString();
      item->setText(PlotStyleColumn, style.isEmpty() ? QStringLiteral("Normal") : style);
    }
    // Layer 0 keeps its name.
    Qt::ItemFlags flags = Qt::ItemIsEnabled | Qt::ItemIsSelectable;
    if (name != QStringLiteral("0")) {
      flags |= Qt::ItemIsEditable;
    }
    item->setFlags(flags);
  }
  m_filling = false;
  selectHandle(selected);
}

QString DraftLayerList::selectedHandle() const {
  const QList<QTreeWidgetItem*> items = selectedItems();
  return items.isEmpty() ? QString() : items.first()->data(NameColumn, kHandleRole).toString();
}

void DraftLayerList::selectHandle(const QString& handle) {
  for (int row = 0; row < topLevelItemCount(); ++row) {
    QTreeWidgetItem* item = topLevelItem(row);
    if (!handle.isEmpty() && item->data(NameColumn, kHandleRole).toString() == handle) {
      setCurrentItem(item);
      return;
    }
  }
  clearSelection();
}

QString DraftLayerList::handleOf(int row) const {
  const QTreeWidgetItem* item = topLevelItem(row);
  return item != nullptr ? item->data(NameColumn, kHandleRole).toString() : QString();
}

QString DraftLayerList::selectedName() const {
  const QList<QTreeWidgetItem*> items = selectedItems();
  return items.isEmpty() ? QString() : items.first()->data(NameColumn, kNameRole).toString();
}

QString DraftLayerList::nameOf(int row) const {
  const QTreeWidgetItem* item = topLevelItem(row);
  return item != nullptr ? item->data(NameColumn, kNameRole).toString() : QString();
}

void DraftLayerList::clickCell(int row, int column) {
  const QTreeWidgetItem* item = topLevelItem(row);
  if (item == nullptr || m_filling) {
    return;
  }
  const QString name = item->data(NameColumn, kNameRole).toString();
  const bool on = item->data(column, kStateRole).toBool();
  if (column == CurrentColumn) {
    if (!on) {
      emit currentChosen(name);
    }
    return;
  }
  const QString key = toggleKey(column);
  if (!key.isEmpty() && !isColumnHidden(column)) {
    emit toggled(name, key, !on);
  }
}

QList<QPair<QString, QPoint>> DraftLayerList::cellCenters() const {
  QList<QPair<QString, QPoint>> cells;
  for (int row = 0; row < topLevelItemCount(); ++row) {
    QTreeWidgetItem* item = topLevelItem(row);
    const QString layer = item->data(NameColumn, kNameRole).toString();
    for (int column = NameColumn; column < ColumnCount; ++column) {
      const QString key = column == NameColumn      ? QStringLiteral("name")
                          : column == CurrentColumn ? QStringLiteral("current")
                                                    : toggleKey(column);
      if (key.isEmpty() || isColumnHidden(column)) {
        continue;
      }
      const QRect box = visualRect(indexFromItem(item, column));
      if (box.isValid() && viewport()->rect().contains(box.center())) {
        cells.append(qMakePair(QStringLiteral("%1/%2").arg(layer, key), box.center()));
      }
    }
  }
  return cells;
}

// --- The Properties section's rows (mitcad#5217) ------------------------------

namespace {

// The geometry rows' labels the app translates (the model's English ones,
// core/drafting/src/properties.rs), then each kind's own
// (core/drafting/src/properties/palette.rs); an attribute's tag, a dynamic
// property's and a table cell's label are shown as the model has them.
const char* const kRowLabels[] = {
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Start"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "End"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Length"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Angle"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Delta X"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Delta Y"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Center"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Radius"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Diameter"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Circumference"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Area"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Start Angle"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "End Angle"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Total Angle"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Arc Length"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Major Radius"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Minor Radius"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Radius Ratio"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Position"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Vertices"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Global Width"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Width"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Base Point"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Contents"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Height"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Rotation"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Scale X"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Scale Y"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Name"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Style"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Justify"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Width Factor"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Obliquing"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Annotative"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Line Spacing Factor"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Line Spacing Style"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Background Mask"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Mask Offset"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Column Count"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Column Width"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Gutter Width"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Column Height"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Tag"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Prompt"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Default"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Invisible"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Constant"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Verify"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Preset"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Degree"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Control Points"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Fit Points"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Fit Tolerance"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Closed"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Pattern Name"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Scale"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Spacing"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Double"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Island Detection"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Associative"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Gradient"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Gradient Angle"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Color 1"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Color 2"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Dim Style"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Text Override"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Measurement"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Text Height"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Arrow Size"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Ext Line Ext"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Ext Line Offset"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Precision"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Arrowhead"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Leader Type"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Landing"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Multileader Style"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Arrowhead Size"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Dogleg"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Landing Gap"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Overall Scale"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Table Style"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Rows"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Columns"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Fade"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Brightness"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Contrast"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Show Clipped"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Custom Scale"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Display Locked"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Frozen Layers"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Justification"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Vertex 1"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Vertex 2"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Vertex 3"),
    QT_TRANSLATE_NOOP("DrawingWorkspace", "Vertex 4"),
};

// The words of a row's choices the app translates (the model's Yes and
// No); every other choice (a style's, a pattern's name) as the model has
// it.
const char* const kChoiceWords[] = {QT_TRANSLATE_NOOP("Choice", "Yes"), QT_TRANSLATE_NOOP("Choice", "No")};

} // namespace

QString draftRowLabel(const QString& label) {
  // An angle's row carries its unit, as the 3D panels' Rotation (°) does
  // (UI conventions, Text style rule 7; mitcad#5347): the model's angles
  // are in degrees.
  static const QStringList angles{QStringLiteral("Angle"),       QStringLiteral("Start Angle"),
                                  QStringLiteral("End Angle"),   QStringLiteral("Total Angle"),
                                  QStringLiteral("Rotation"),    QStringLiteral("Obliquing"),
                                  QStringLiteral("Gradient Angle")};
  const QString unit = angles.contains(label) ? QStringLiteral(" (°)") : QString();
  for (const char* known : kRowLabels) {
    if (label == QLatin1String(known)) {
      return QCoreApplication::translate("DrawingWorkspace", known) + unit;
    }
  }
  return label + unit;
}

QString draftChoiceText(const QString& value) {
  for (const char* known : kChoiceWords) {
    if (value == QLatin1String(known)) {
      return QCoreApplication::translate("Choice", known);
    }
  }
  return value;
}

QString draftRowFieldName(const QString& key) {
  QString name = key;
  for (QChar& c : name) {
    if (!c.isLetterOrNumber()) {
      c = QLatin1Char('_');
    }
  }
  return QStringLiteral("draftGeometry_") + name;
}

QList<DraftPropertyRow> draftPropertyRows(const QJsonObject& answer, bool locked) {
  const QJsonArray rows = answer.contains(QStringLiteral("rows")) ? answer.value(QStringLiteral("rows")).toArray()
                                                                  : answer.value(QStringLiteral("geometry")).toArray();
  QList<DraftPropertyRow> out;
  for (const QJsonValue& value : rows) {
    const QJsonObject row = value.toObject();
    DraftPropertyRow shown;
    shown.key = row.value(QStringLiteral("key")).toString();
    shown.label = draftRowLabel(row.value(QStringLiteral("label")).toString());
    shown.shown = row.value(QStringLiteral("shown")).toString();
    shown.fieldName = draftRowFieldName(shown.key);
    for (const QJsonValue& choice : row.value(QStringLiteral("choices")).toArray()) {
      shown.choices << choice.toString();
      shown.choiceTexts << draftChoiceText(choice.toString());
    }
    if (!row.value(QStringLiteral("editable")).toBool() || locked) {
      shown.field = DraftPropertyRow::Field::Shown;
    } else if (!shown.choices.isEmpty()) {
      shown.field = DraftPropertyRow::Field::Choice;
      // A value its list lacks (a style the drawing no longer has) is
      // offered too, so that it shows chosen.
      if (!shown.shown.isEmpty() && !shown.choices.contains(shown.shown, Qt::CaseInsensitive)) {
        shown.choices << shown.shown;
        shown.choiceTexts << draftChoiceText(shown.shown);
      }
    } else {
      shown.field = DraftPropertyRow::Field::Typed;
    }
    out << shown;
  }
  return out;
}

QJsonObject draftRowChange(const DraftPropertyRow& row, const QString& typed) {
  // Nothing typed where the entities differ, or the value it shows: no
  // change.
  if (typed == row.shown || (row.shown.isEmpty() && typed.trimmed().isEmpty())) {
    return QJsonObject();
  }
  return QJsonObject{{row.key, typed}};
}

void DraftLayerList::drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const {
  QTreeWidget::drawRow(painter, paintTableRowBand(painter, this, option, index), index);
}

} // namespace mitcad
