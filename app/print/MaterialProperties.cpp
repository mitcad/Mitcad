// SPDX-License-Identifier: MIT
#include "MaterialProperties.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QFont>
#include <QFormLayout>
#include <QFrame>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRect>
#include <QRegularExpression>
#include <QScrollArea>
#include <QSettings>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Command.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "PrintLibrary.hpp"
#include "MachiningProperties.hpp"
#include "RubberProperties.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* field) {
  return object.value(QLatin1String(field)).toString();
}

// The window everything is logged against: the main window, the topmost
// owner of `widget`'s window.
QWidget* mainWindowOf(QWidget* widget) {
  QWidget* top = widget->window();
  while (top->parentWidget() != nullptr) {
    top = top->parentWidget()->window();
  }
  return top;
}

// A class's title for the dataset's list.
QString classTitle(const QString& id) {
  if (id == QStringLiteral("metal")) {
    return QObject::tr("Metal");
  }
  if (id == QStringLiteral("plastic")) {
    return QObject::tr("General Plastic");
  }
  if (id == QStringLiteral("fdm_plastic")) {
    return QObject::tr("FDM Plastic");
  }
  if (id == QStringLiteral("resin")) {
    return QObject::tr("Resin");
  }
  if (id == QStringLiteral("wood")) {
    return QObject::tr("Wood");
  }
  return QObject::tr("Other");
}

// Which region's grades the dataset's list shows, kept in the settings
// (mitcad#7235): empty (all), `european` or `american`.
const char* kDatasetRegionKey = "materials/datasetRegion";

// A number and its unit in one piece for a text that wraps its words
// (mitcad#7498): a nonbreaking space between them, and a word joiner (no
// width, no mark) after a slash of the unit, where a line could end too
// ("11.5 µm/" and "(m·°C)" on the next).
QString sizeInOnePiece(const QString& number, QString unit) {
  if (unit.isEmpty()) {
    return number;
  }
  return number + QChar(0x00A0) + unit.replace(QLatin1Char('/'), QStringLiteral("/\u2060"));
}

// `words` with the millimeters and percentages in it kept beside their
// numbers: "up to 16 mm thick", "30 % glass fiber". On the finished text, so
// that a translation needs no nonbreaking space of its own.
QString withSizesInOnePiece(QString words) {
  static const QRegularExpression size(QStringLiteral("([0-9]) (mm|%)(?![A-Za-z0-9])"));
  return words.replace(size, QStringLiteral("\\1\u00a0\\2"));
}

// What a value of the dataset is (mitcad#7235): "minimum, up to 16 mm
// thick"; empty for an entry that does not say. The sizes are the
// standards', in mm in every design.
QString valueNoteText(const QJsonObject& note) {
  const QString kind = text(note, "kind");
  QStringList parts;
  if (kind == QStringLiteral("minimum")) {
    parts << QObject::tr("minimum");
  } else if (kind == QStringLiteral("typical")) {
    parts << QObject::tr("typical");
  } else if (kind == QStringLiteral("characteristic")) {
    parts << QObject::tr("characteristic");
  }
  const QString gauge = text(note, "gauge");
  if (!gauge.isEmpty()) {
    parts << gauge; // the elongation's gauge length as the standards write it: A, A80
  }
  const bool diameter = text(note, "of") == QStringLiteral("diameter");
  const QJsonValue from = note.value(QStringLiteral("from"));
  const QJsonValue to = note.value(QStringLiteral("to"));
  if (from.isDouble() && from == to) {
    const QString only = materialValueText(to.toDouble());
    parts << (diameter ? QObject::tr("diameter %1 mm").arg(only) : QObject::tr("%1 mm thick").arg(only));
  } else if (from.isDouble() && to.isDouble()) {
    const QString least = materialValueText(from.toDouble());
    const QString most = materialValueText(to.toDouble());
    parts << (diameter ? QObject::tr("diameter %1 to %2 mm").arg(least, most)
                       : QObject::tr("%1 to %2 mm thick").arg(least, most));
  } else if (to.isDouble()) {
    const QString most = materialValueText(to.toDouble());
    parts << (diameter ? QObject::tr("diameter up to %1 mm").arg(most) : QObject::tr("up to %1 mm thick").arg(most));
  } else if (from.isDouble()) {
    const QString least = materialValueText(from.toDouble());
    parts << (diameter ? QObject::tr("diameter over %1 mm").arg(least) : QObject::tr("over %1 mm thick").arg(least));
  }
  return withSizesInOnePiece(parts.join(QStringLiteral(", ")));
}

// A source as the window lists it: its words, then its address as a link
// that shows the site's name.
QString sourceLine(int number, const QString& source) {
  const qsizetype at = source.lastIndexOf(QStringLiteral("https://"));
  QString words = at >= 0 ? source.left(at).trimmed() : source;
  while (words.endsWith(QLatin1Char(','))) {
    words.chop(1);
  }
  QString line = QStringLiteral("[%1] %2").arg(number).arg(words.toHtmlEscaped());
  if (at >= 0) {
    const QString address = source.mid(at).trimmed();
    QString site = address.mid(8).section(QLatin1Char('/'), 0, 0);
    if (site.startsWith(QStringLiteral("www."))) {
      site = site.mid(4);
    }
    line += QStringLiteral(", <a href=\"%1\">%2</a>").arg(address.toHtmlEscaped(), site.toHtmlEscaped());
  }
  return line;
}

} // namespace

MaterialUnit MaterialUnits::unit(const QString& quantity) const {
  return quantities.value(quantity, MaterialUnit{});
}

MaterialUnits MaterialUnits::fromAnswer(const QJsonObject& answer) {
  MaterialUnits units;
  units.system = answer.value(QStringLiteral("units")).toString(units.system);
  units.temperature = answer.value(QStringLiteral("temperature")).toString(units.temperature);
  const QJsonObject quantities = answer.value(QStringLiteral("quantities")).toObject();
  for (auto it = quantities.begin(); it != quantities.end(); ++it) {
    const QJsonObject unit = it.value().toObject();
    MaterialUnit made;
    made.symbol = text(unit, "symbol");
    made.scale = unit.value(QStringLiteral("scale")).toDouble(1.0);
    made.offset = unit.value(QStringLiteral("offset")).toDouble(0.0);
    if (made.scale == 0.0) {
      made.scale = 1.0;
    }
    units.quantities.insert(it.key(), made);
  }
  units.properties = answer.value(QStringLiteral("properties")).toArray();
  units.curves = answer.value(QStringLiteral("curves")).toArray();
  units.printing = answer.value(QStringLiteral("printing")).toArray();
  return units;
}

MaterialUnits MaterialUnits::ask(const CommandContext& model) {
  try {
    return fromAnswer(model.queryObject({{QStringLiteral("query"), QStringLiteral("material_units")},
                                         {QStringLiteral("temperature"), preferredTemperatureUnit()}}));
  } catch (const std::exception& e) {
    qWarning().noquote() << "Material units:" << logname::text(e.what());
    return MaterialUnits{};
  }
}

QString preferredTemperatureUnit() { return GeneralSettings::load().temperatureUnit; }

void applyTemperaturePreference() {
  const QString unit = preferredTemperatureUnit();
  try {
    set_temperature_unit(rustStr(unit.toUtf8()));
  } catch (const std::exception& e) {
    qWarning().noquote() << "Temperature unit:" << logname::text(e.what());
  }
}

QString materialValueText(double value) {
  if (!std::isfinite(value)) {
    return QString();
  }
  if (value == 0.0) {
    return QStringLiteral("0");
  }
  const int magnitude = static_cast<int>(std::floor(std::log10(std::abs(value))));
  const int decimals = std::max(0, 5 - magnitude);
  double rounded = value;
  if (magnitude >= 6) {
    const double step = std::pow(10.0, magnitude - 5);
    rounded = std::round(value / step) * step;
  }
  QString shown = QString::number(rounded, 'f', decimals);
  while (shown.contains(QLatin1Char('.')) && (shown.endsWith(QLatin1Char('0')) || shown.endsWith(QLatin1Char('.')))) {
    shown.chop(1);
  }
  return shown == QStringLiteral("-0") ? QStringLiteral("0") : shown;
}

QString materialCurveText(const QJsonArray& points, const MaterialUnit& unit) {
  QStringList pairs;
  for (const QJsonValue& value : points) {
    const QJsonArray point = value.toArray();
    pairs << QStringLiteral("%1 %2").arg(materialValueText(point.at(0).toDouble()),
                                          materialValueText(unit.shown(point.at(1).toDouble())));
  }
  if (pairs.isEmpty()) {
    return QString();
  }
  return QStringLiteral("%1 %2").arg(pairs.join(QStringLiteral("; ")), unit.symbol).trimmed();
}

QString materialReferenceText(const QJsonObject& fields) {
  const QJsonObject reference = fields.value(QStringLiteral("reference")).toObject();
  QStringList parts;
  for (const char* field : {"source", "material", "grade"}) {
    QString part = text(reference, field).trimmed();
    if (!part.isEmpty()) {
      parts << part.replace(QLatin1Char('_'), QLatin1Char(' '));
    }
  }
  return parts.join(QStringLiteral(", "));
}

MaterialPropertiesBox::MaterialPropertiesBox(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("materialProperties"));
  auto* box = new QVBoxLayout(this);
  box->setContentsMargins(0, 0, 0, 0);
  m_rows = new QWidget;
  box->addWidget(m_rows);
  // How it is cut (mitcad#7215).
  m_machining = new MachiningBox;
  box->addWidget(m_machining);
  connect(m_machining, &MachiningBox::changeRequested, this, [this](const QJsonObject& change, const QString& what) {
    m_error->hide();
    emit changeRequested(change, what);
  });
  connect(m_machining, &MachiningBox::refused, this, &MaterialPropertiesBox::setError);
  connect(m_machining, &MachiningBox::fieldsChanged, this, &MaterialPropertiesBox::fieldsChanged);
  // A rubber's law (mitcad#6862), under the other groups.
  m_rubber = new RubberBox;
  box->addWidget(m_rubber);
  connect(m_rubber, &RubberBox::changeRequested, this, &MaterialPropertiesBox::changeRequested);
  connect(m_rubber, &RubberBox::fieldsChanged, this, &MaterialPropertiesBox::fieldsChanged);
  // Where the values came from, and to check them (mitcad#1213); not that
  // they are typical: a European grade's are often a standard's least (mitcad#7500).
  m_reference = new QLabel;
  m_reference->setObjectName(QStringLiteral("materialReference"));
  m_reference->setWordWrap(true);
  m_reference->setTextInteractionFlags(Qt::TextSelectableByMouse);
  box->addWidget(m_reference);
  m_caution = new QLabel(tr("Check the values against the supplier's data."));
  m_caution->setObjectName(QStringLiteral("materialCaution"));
  m_caution->setWordWrap(true);
  setRoleStyleSheet(m_caution, ColorRole::TextSecondary);
  box->addWidget(m_caution);
  m_error = new QLabel;
  m_error->setWordWrap(true);
  setErrorStyleSheet(m_error);
  m_error->hide();
  box->addWidget(m_error);
  rebuild();
}

void MaterialPropertiesBox::setQuery(std::function<QJsonObject(const QJsonObject&)> query) {
  m_machining->setQuery(query);
  m_rubber->setQuery(std::move(query));
}

void MaterialPropertiesBox::setUnits(const MaterialUnits& units) {
  const bool same = units.system == m_units.system && units.temperature == m_units.temperature &&
                    units.properties == m_units.properties && units.curves == m_units.curves &&
                    units.printing == m_units.printing && !m_fields.isEmpty();
  m_units = units;
  if (!same) {
    rebuild();
    m_rubber->setUnits(units);
    m_machining->setUnits(units);
  }
  setMaterial(m_fieldsShown, m_editable, m_printing);
}

void MaterialPropertiesBox::rebuild() {
  // The rows again: the groups and their fields, each with its unit.
  delete m_rows->layout();
  for (QWidget* child : m_rows->findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    delete child;
  }
  m_fields.clear();
  m_groups.clear();
  auto* form = new QFormLayout(m_rows);
  form->setContentsMargins(0, 8, 0, 0);
  const auto heading = [this, &form](const QString& title) {
    auto* label = new QLabel(title);
    QFont bold = label->font();
    bold.setBold(true);
    label->setFont(bold);
    form->addRow(label);
    m_groups.append(std::pair<QLabel*, QVector<int>>(label, QVector<int>()));
  };
  const auto addField = [this, &form](const QJsonObject& entry, bool printing) {
    Field field;
    field.key = text(entry, "key");
    field.name = text(entry, "name");
    field.quantity = printing ? QStringLiteral("temperature") : text(entry, "quantity");
    field.printing = printing;
    auto* row = new QHBoxLayout;
    field.edit = new QLineEdit;
    field.edit->setObjectName(QStringLiteral("materialProperty_") + field.key);
    field.edit->setAccessibleName(field.name);
    // The same widths as Density's and the settings form's fields.
    field.edit->setFixedWidth(150);
    field.edit->setPlaceholderText(tr("Not given"));
    row->addWidget(field.edit);
    field.unit = new QLabel(m_units.unit(field.quantity).symbol);
    field.unit->setFixedWidth(80);
    row->addWidget(field.unit);
    row->addStretch(1);
    field.label = new QLabel(field.name);
    form->addRow(field.label, row);
    const int index = static_cast<int>(m_fields.size());
    connect(field.edit, &QLineEdit::editingFinished, this, [this, index] { finish(index); });
    m_fields.append(field);
    if (!m_groups.isEmpty()) {
      m_groups.last().second.append(index);
    }
  };
  // The curves (mitcad#3353, mitcad#6150) after their group's values.
  m_curves.clear();
  QList<QJsonObject> waiting;
  for (const QJsonValue& value : std::as_const(m_units.curves)) {
    waiting.append(value.toObject());
  }
  const auto addCurvesOf = [this, &waiting](const QString& group) {
    for (qsizetype i = 0; i < waiting.size();) {
      if (text(waiting[i], "group") == group) {
        addCurve(waiting.takeAt(i));
      } else {
        ++i;
      }
    }
  };
  QString group;
  for (const QJsonValue& value : std::as_const(m_units.properties)) {
    const QJsonObject entry = value.toObject();
    if (text(entry, "group") != group) {
      addCurvesOf(group);
      group = text(entry, "group");
      heading(text(entry, "group_title"));
    }
    addField(entry, false);
  }
  addCurvesOf(group);
  while (!waiting.isEmpty()) {
    const QJsonObject curve = waiting.first();
    heading(text(curve, "group_title"));
    addCurvesOf(text(curve, "group"));
  }
  if (!m_units.printing.isEmpty()) {
    heading(tr("Printing"));
    for (const QJsonValue& value : std::as_const(m_units.printing)) {
      addField(value.toObject(), true);
    }
  }
}

void MaterialPropertiesBox::addCurve(const QJsonObject& entry) {
  auto* form = qobject_cast<QFormLayout*>(m_rows->layout());
  if (form == nullptr || entry.isEmpty()) {
    return;
  }
  Curve curve;
  curve.key = text(entry, "key");
  curve.name = text(entry, "name");
  curve.quantity = text(entry, "stress_quantity");
  curve.group = static_cast<int>(m_groups.size()) - 1;
  curve.box = new QWidget;
  auto* column = new QVBoxLayout(curve.box);
  column->setContentsMargins(0, 0, 0, 0);
  // Strain and true stress (cycles and stress amplitude), the stress in the
  // design's unit.
  curve.table = new QTableWidget(0, 2);
  curve.table->setObjectName(QStringLiteral("materialProperty_") + curve.key);
  curve.table->setAccessibleName(curve.name);
  const QString stress = text(entry, "stress_name");
  const QString symbol = m_units.unit(curve.quantity).symbol;
  curve.table->setHorizontalHeaderLabels(
      {text(entry, "strain_name"), symbol.isEmpty() ? stress : QStringLiteral("%1 (%2)").arg(stress, symbol)});
  curve.table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
  mac::styleListTable(curve.table);
  curve.table->setSelectionMode(QAbstractItemView::SingleSelection);
  // As wide as a field and its unit; a few points high, then it scrolls.
  curve.table->setFixedWidth(236);
  curve.table->setFixedHeight(150);
  column->addWidget(curve.table);
  auto* buttons = new QHBoxLayout;
  const QString names = curve.isFirst() ? QString() : QStringLiteral("_") + curve.key;
  curve.add = new QPushButton(tr("Add Point"));
  curve.add->setObjectName(QStringLiteral("materialCurveAdd") + names);
  curve.add->setToolTip(tr("Add a point after the current one"));
  curve.remove = new QPushButton(tr("Remove Point"));
  curve.remove->setObjectName(QStringLiteral("materialCurveRemove") + names);
  curve.remove->setToolTip(tr("Remove the current point"));
  for (QPushButton* button : {curve.add, curve.remove}) {
    button->setAutoDefault(false);
    buttons->addWidget(button);
  }
  buttons->addStretch(1);
  column->addLayout(buttons);
  curve.label = new QLabel(curve.name);
  form->addRow(curve.label, curve.box);
  const qsizetype index = m_curves.size();
  m_curves.append(curve);
  connect(curve.table, &QTableWidget::itemChanged, this, [this, index] { curveEdited(index); });
  connect(curve.add, &QPushButton::clicked, this, [table = curve.table] {
    const int row = table->currentRow() >= 0 ? table->currentRow() + 1 : table->rowCount();
    {
      const QSignalBlocker quiet(table);
      table->insertRow(row);
      table->setItem(row, 0, new QTableWidgetItem);
      table->setItem(row, 1, new QTableWidgetItem);
    }
    table->setCurrentCell(row, 0);
    table->setFocus(Qt::OtherFocusReason);
    table->editItem(table->item(row, 0));
  });
  connect(curve.remove, &QPushButton::clicked, this, [this, index, table = curve.table] {
    const int row = table->currentRow() >= 0 ? table->currentRow() : table->rowCount() - 1;
    if (row >= 0) {
      table->removeRow(row);
      curveEdited(index);
    }
  });
}

void MaterialPropertiesBox::fillCurve(Curve& curve, const QJsonArray& points) {
  curve.shown = points;
  curve.stale = false;
  const QSignalBlocker quiet(curve.table);
  curve.table->setRowCount(0);
  const MaterialUnit unit = m_units.unit(curve.quantity);
  for (const QJsonValue& value : points) {
    const QJsonArray point = value.toArray();
    const int row = curve.table->rowCount();
    curve.table->insertRow(row);
    curve.table->setItem(row, 0, new QTableWidgetItem(materialValueText(point.at(0).toDouble())));
    curve.table->setItem(row, 1, new QTableWidgetItem(materialValueText(unit.shown(point.at(1).toDouble()))));
  }
}

void MaterialPropertiesBox::curveEdited(qsizetype index) {
  if (index < 0 || index >= m_curves.size() || !m_editable) {
    return;
  }
  Curve& curve = m_curves[index];
  const MaterialUnit unit = m_units.unit(curve.quantity);
  QJsonArray points;
  for (int row = 0; row < curve.table->rowCount(); ++row) {
    const QTableWidgetItem* strainItem = curve.table->item(row, 0);
    const QTableWidgetItem* stressItem = curve.table->item(row, 1);
    const QString strainText = strainItem != nullptr ? strainItem->text().trimmed() : QString();
    const QString stressText = stressItem != nullptr ? stressItem->text().trimmed() : QString();
    if (strainText.isEmpty() && stressText.isEmpty()) {
      continue; // an empty row is no point
    }
    if (strainText.isEmpty() || stressText.isEmpty()) {
      return; // waits for its other value
    }
    const std::optional<double> strain = parsePlainNumber(strainText);
    const std::optional<double> stress = parsePlainNumber(stressText);
    if (!strain || !stress) {
      setError(tr("%1: use a number for both values of point %2.").arg(curve.name).arg(row + 1));
      return;
    }
    points.append(QJsonArray{*strain, unit.model(*stress)});
  }
  if (points == curve.shown) {
    return;
  }
  m_error->hide();
  curve.shown = points;
  const QString key = curve.key;
  // The whole curve; an empty one is not given (null takes it away).
  emit changeRequested(
      {{QStringLiteral("properties"), QJsonObject{{key, points.isEmpty() ? QJsonValue() : QJsonValue(points)}}}},
      QStringLiteral("%1 = %2").arg(
          key, points.isEmpty() ? QStringLiteral("not given") : materialCurveText(points, unit)));
}

void MaterialPropertiesBox::setSearch(const QString& search) {
  if (search == m_search) {
    return;
  }
  m_search = search;
  applyVisibility();
}

void MaterialPropertiesBox::applyVisibility() {
  bool anyShown = false;
  for (Field& field : m_fields) {
    const bool shown = (!field.printing || m_printing) &&
                       (m_search.isEmpty() || field.name.contains(m_search, Qt::CaseInsensitive));
    field.edit->setVisible(shown);
    field.unit->setVisible(shown);
    field.label->setVisible(shown);
    anyShown = anyShown || shown;
  }
  // A curve as a field; its buttons only where it can be changed.
  for (const Curve& curve : std::as_const(m_curves)) {
    const bool shown = m_search.isEmpty() || curve.name.contains(m_search, Qt::CaseInsensitive);
    curve.label->setVisible(shown);
    curve.box->setVisible(shown);
    curve.add->setVisible(m_editable);
    curve.remove->setVisible(m_editable);
    anyShown = anyShown || shown;
  }
  for (int group = 0; group < m_groups.size(); ++group) {
    const auto& [label, indices] = m_groups[group];
    bool any = false;
    for (const Curve& curve : std::as_const(m_curves)) {
      any = any || (curve.group == group && curve.label->isVisibleTo(this));
    }
    for (int index : indices) {
      any = any || m_fields[index].label->isVisibleTo(this);
    }
    label->setVisible(any);
  }
  const bool machining = m_search.isEmpty() || MachiningBox::matches(m_search);
  m_machining->setVisible(machining);
  anyShown = anyShown || machining;
  const bool rubber = m_search.isEmpty() || RubberBox::matches(m_search);
  m_rubber->setVisible(rubber);
  anyShown = anyShown || rubber;
  // Its labels in one column with those above.
  int labels = 0;
  for (const Field& field : std::as_const(m_fields)) {
    labels = std::max(labels, field.label->isVisibleTo(this) ? field.label->sizeHint().width() : 0);
  }
  for (const Curve& curve : std::as_const(m_curves)) {
    labels = std::max(labels, curve.label->isVisibleTo(this) ? curve.label->sizeHint().width() : 0);
  }
  m_machining->setLabelWidth(labels);
  m_rubber->setLabelWidth(labels);
  // Where the values came from and to check them: with the values.
  const bool lines = m_search.isEmpty() || anyShown;
  m_reference->setVisible(lines && !m_reference->text().isEmpty());
  m_caution->setVisible(lines);
}

void MaterialPropertiesBox::setMaterial(const QJsonObject& fields, bool editable, bool printing) {
  const QString previousId = text(m_fieldsShown, "id");
  m_fieldsShown = fields;
  m_editable = editable;
  m_printing = printing;
  const QJsonObject properties = fields.value(QStringLiteral("properties")).toObject();
  const QJsonObject filament = fields.value(QStringLiteral("filament")).toObject();
  for (Field& field : m_fields) {
    const QJsonValue value = field.printing ? filament.value(field.key) : properties.value(field.key);
    field.given = value.isDouble();
    field.shown = field.given ? materialValueText(m_units.unit(field.quantity).shown(value.toDouble())) : QString();
    if (!field.edit->hasFocus() || !field.edit->isModified()) {
      field.edit->setText(field.shown);
      field.edit->setModified(false);
    }
    field.edit->setReadOnly(!editable);
    field.unit->setText(m_units.unit(field.quantity).symbol);
  }
  // A curve filled again only when the material's differs from what the
  // table stands for, so that a point being typed stays (mitcad#3353).
  for (Curve& curve : m_curves) {
    const QJsonArray points = properties.value(curve.key).toArray();
    if (curve.stale || points != curve.shown || text(fields, "id") != previousId) {
      fillCurve(curve, points);
    }
    curve.table->setEditTriggers(editable ? QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                                                QAbstractItemView::AnyKeyPressed | QAbstractItemView::SelectedClicked
                                          : QAbstractItemView::EditTriggers(QAbstractItemView::NoEditTriggers));
  }
  m_machining->setMachining(fields.value(QStringLiteral("machining")).toObject(), editable);
  m_rubber->setRubber(text(fields, "id"), properties, editable);
  const QString reference = materialReferenceText(fields);
  m_reference->setText(reference.isEmpty() ? QString() : tr("Source: %1").arg(reference));
  applyVisibility();
  m_error->hide();
}

void MaterialPropertiesBox::setError(const QString& message) {
  m_error->setText(message);
  m_error->setVisible(!message.isEmpty());
}

void MaterialPropertiesBox::finish(int index) {
  if (index < 0 || index >= m_fields.size() || !m_editable) {
    return;
  }
  Field& field = m_fields[index];
  const QString typed = field.edit->text().trimmed();
  if (typed == field.shown) {
    return;
  }
  const QString setName = field.printing ? QStringLiteral("filament") : QStringLiteral("properties");
  if (typed.isEmpty()) {
    // An emptied field: the value is not given (null takes it away).
    if (field.given) {
      emit changeRequested({{setName, QJsonObject{{field.key, QJsonValue()}}}},
                           QStringLiteral("%1 = not given").arg(field.key));
    }
    return;
  }
  const std::optional<double> number = parsePlainNumber(typed);
  if (!number) {
    setError(tr("%1: use a number, or leave it empty when it is not given.").arg(field.name));
    field.edit->setText(field.shown);
    return;
  }
  m_error->hide();
  const double model = m_units.unit(field.quantity).model(*number);
  emit changeRequested({{setName, QJsonObject{{field.key, model}}}},
                       QStringLiteral("%1 = %2 %3").arg(field.key, materialValueText(*number),
                                                        m_units.unit(field.quantity).symbol)
                           .trimmed());
}

QString MaterialPropertiesBox::shownText() const {
  QStringList parts;
  for (const Field& field : m_fields) {
    if (field.printing && !m_printing) {
      continue;
    }
    const QString symbol = m_units.unit(field.quantity).symbol;
    parts << (field.given ? QStringLiteral("%1 %2 %3").arg(field.name, field.shown, symbol).trimmed()
                          : QStringLiteral("%1 not given").arg(field.name));
  }
  for (const Curve& curve : m_curves) {
    const QString points = materialCurveText(curve.shown, m_units.unit(curve.quantity));
    parts << (points.isEmpty() ? QStringLiteral("%1 not given").arg(curve.name)
                               : QStringLiteral("%1 %2").arg(curve.name, points));
  }
  return parts.join(QStringLiteral(" | "));
}

QStringList MaterialPropertiesBox::places(const QString& prefix,
                                          const std::function<QString(QWidget*, const QPoint&)>& at) const {
  QStringList lines;
  for (const Field& field : m_fields) {
    if (field.edit->isVisibleTo(window())) {
      lines << QStringLiteral("%1 property %2 at %3").arg(prefix, field.key, at(field.edit, field.edit->rect().center()));
    }
  }
  for (const Curve& curve : m_curves) {
    if (!curve.table->isVisibleTo(window())) {
      continue;
    }
    lines << QStringLiteral("%1 property %2 at %3")
                 .arg(prefix, curve.key, at(curve.table, curve.table->rect().center()));
    if (curve.add->isVisibleTo(window())) {
      const QString named = curve.isFirst() ? QStringLiteral("curve") : curve.key;
      lines << QStringLiteral("%1 %2 add at %3").arg(prefix, named, at(curve.add, curve.add->rect().center()));
      lines << QStringLiteral("%1 %2 remove at %3").arg(prefix, named, at(curve.remove, curve.remove->rect().center()));
    }
  }
  lines << m_machining->places(prefix, at);
  lines << m_rubber->places(prefix, at);
  return lines;
}

MaterialDatasetDialog::MaterialDatasetDialog(const CommandContext& model, const MaterialUnits& units,
                                             const QString& wanted, QWidget* parent)
    : QDialog(parent), m_model(model), m_units(units) {
  setWindowTitle(tr("Material Dataset"));
  setObjectName(QStringLiteral("materialDataset"));
  resize(720, 520);
  auto* layout = new QVBoxLayout(this);
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("materialDatasetSearch"));
  m_search->setPlaceholderText(tr("Search materials and grades"));
  m_search->setAccessibleName(tr("Search"));
  m_search->setClearButtonEnabled(true);
  m_search->setText(wanted);
  // Where the grades are from (mitcad#7235), beside the search: both narrow
  // the list.
  m_region = new QComboBox;
  m_region->setObjectName(QStringLiteral("materialDatasetRegion"));
  m_region->addItem(tr("All"), QString());
  m_region->addItem(tr("European"), QStringLiteral("european"));
  m_region->addItem(tr("American"), QStringLiteral("american"));
  m_region->setAccessibleName(tr("Grades"));
  m_region->setToolTip(tr("List every material, or only the European or the American grades"));
  const QString kept = QSettings().value(QLatin1String(kDatasetRegionKey)).toString();
  m_region->setCurrentIndex(std::max(0, m_region->findData(kept)));
  auto* regionLabel = new QLabel(tr("Grades"));
  regionLabel->setBuddy(m_region);
  auto* narrow = new QHBoxLayout;
  narrow->addWidget(m_search, 1);
  narrow->addWidget(regionLabel);
  narrow->addWidget(m_region);
  layout->addLayout(narrow);
  auto* middle = new QHBoxLayout;
  m_list = new QTreeWidget;
  m_list->setObjectName(QStringLiteral("materialDatasetList"));
  m_list->setAccessibleName(tr("Materials of the dataset"));
  m_list->setColumnCount(2);
  m_list->setHeaderLabels({tr("Material"), tr("Class")});
  m_list->setRootIsDecorated(false);
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  // Several at once (mitcad#1706): Ctrl and Shift, Ctrl+A or Select All.
  m_list->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_list->header()->setSectionResizeMode(0, QHeaderView::Stretch);
  m_list->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
  m_list->header()->setStretchLastSection(false);
  styleItemList(m_list);
  middle->addWidget(m_list, 3);
  m_details = new QLabel;
  m_details->setObjectName(QStringLiteral("materialDatasetDetails"));
  m_details->setWordWrap(true);
  m_details->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_details->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_sources = new QLabel;
  m_sources->setObjectName(QStringLiteral("materialDatasetSources"));
  m_sources->setAccessibleName(tr("Sources of the values"));
  m_sources->setWordWrap(true);
  m_sources->setTextFormat(Qt::RichText);
  m_sources->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_sources->setTextInteractionFlags(Qt::TextBrowserInteraction);
  m_sources->setOpenExternalLinks(true);
  setRoleStyleSheet(m_sources, ColorRole::TextSecondary);
  // The values and their sources scroll together: a grade's are longer than
  // the window.
  auto* shown = new QWidget;
  auto* shownBox = new QVBoxLayout(shown);
  shownBox->setContentsMargins(0, 0, 0, 0);
  shownBox->addWidget(m_details);
  shownBox->addWidget(m_sources);
  shownBox->addStretch(1);
  auto* scroll = new QScrollArea;
  scroll->setObjectName(QStringLiteral("materialDatasetValues"));
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setWidgetResizable(true);
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  scroll->setMinimumWidth(260);
  scroll->setWidget(shown);
  middle->addWidget(scroll, 2);
  layout->addLayout(middle, 1);
  // Where the values come from, and to check them (mitcad#1213); not that
  // they are typical, since many are a standard's least (mitcad#7498): the
  // dataset's sources and their licences as the query gives them (the
  // third-party dataset, MitCad's woods and panels, mitcad#1552, and its
  // European grades, mitcad#7235).
  auto* source = new QLabel;
  source->setObjectName(QStringLiteral("materialDatasetSource"));
  source->setWordWrap(true);
  setRoleStyleSheet(source, ColorRole::TextSecondary);
  layout->addWidget(source);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  m_create = buttons->addButton(tr("Create"), QDialogButtonBox::AcceptRole);
  m_create->setObjectName(QStringLiteral("materialDatasetCreate"));
  m_create->setToolTip(tr("Make a material of your own of each one picked, with its values"));
  m_create->setEnabled(false);
  // Every material the search shows picked (mitcad#1706); never the
  // default, so that Enter still creates.
  m_selectAll = buttons->addButton(tr("Select All"), QDialogButtonBox::ActionRole);
  m_selectAll->setObjectName(QStringLiteral("materialDatasetSelectAll"));
  m_selectAll->setToolTip(tr("Pick every material the search shows"));
  m_selectAll->setAutoDefault(false);
  layout->addWidget(buttons);
  // Made the default once the box is in the dialog: before it, the dialog
  // does not record it and makes Cancel, the first button, its default on
  // show, so Enter cancelled.
  m_create->setDefault(true);
  mac::styleDialog(this);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_search, &QLineEdit::textChanged, this, &MaterialDatasetDialog::search);
  connect(m_list, &QTreeWidget::currentItemChanged, this, [this] { showSelected(); });
  connect(m_list, &QTreeWidget::itemSelectionChanged, this, [this] { picked(); });
  connect(m_selectAll, &QPushButton::clicked, this, [this] {
    m_list->selectAll();
    m_list->setFocus(Qt::OtherFocusReason);
  });
  connect(m_list, &QTreeWidget::itemDoubleClicked, this, [this] {
    if (!chosenIds().isEmpty()) {
      accept();
    }
  });
  connect(m_region, &QComboBox::activated, this, [this] {
    QSettings().setValue(QLatin1String(kDatasetRegionKey), m_region->currentData().toString());
    search(m_search->text());
    qDebug().noquote() << QStringLiteral("Material dataset grades: %1, %2 shown")
                              .arg(m_region->currentText())
                              .arg(m_entries.size());
  });
  search(wanted);
  QStringList sources;
  QStringList logged;
  const QJsonArray listed = m_about.value(QStringLiteral("sources")).toArray();
  for (const QJsonValue& value : listed) {
    const QJsonObject named = value.toObject();
    sources << tr("the %1 (%2)").arg(text(named, "name"), text(named, "license"));
    logged << QStringLiteral("%1 (%2)").arg(text(named, "name"), text(named, "license"));
  }
  if (sources.isEmpty()) {
    sources << tr("the %1 (%2)").arg(m_about.value(QStringLiteral("name")).toString(QStringLiteral("material dataset")),
                                     m_about.value(QStringLiteral("license")).toString(QStringLiteral("Apache-2.0")));
  }
  QString from = sources.takeLast();
  if (!sources.isEmpty()) {
    from = tr("%1 and %2").arg(sources.join(QStringLiteral(", ")), from);
  }
  source->setText(tr("Values from %1, converted into the design's units. "
                     "Check them against the supplier's data.")
                      .arg(from));
  qDebug().noquote() << QStringLiteral("Material dataset opened: %1 materials").arg(m_entries.size());
  qDebug().noquote() << QStringLiteral("Material dataset sources: %1").arg(logged.join(QStringLiteral(" | ")));
}

QList<QTreeWidgetItem*> MaterialDatasetDialog::pickedRows() const {
  // In the list's order, not the order they were picked in.
  QList<QTreeWidgetItem*> rows;
  for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
    QTreeWidgetItem* row = m_list->topLevelItem(i);
    if (row->isSelected()) {
      rows << row;
    }
  }
  return rows;
}

QStringList MaterialDatasetDialog::chosenIds() const {
  QStringList ids;
  for (const QTreeWidgetItem* row : pickedRows()) {
    ids << row->data(0, Qt::UserRole).toString();
  }
  return ids;
}

QStringList MaterialDatasetDialog::chosenNames() const {
  QStringList names;
  for (const QTreeWidgetItem* row : pickedRows()) {
    names << row->text(0);
  }
  return names;
}

void MaterialDatasetDialog::picked() {
  const QStringList names = chosenNames();
  m_create->setEnabled(!names.isEmpty());
  const QString logged =
      QStringLiteral("Material dataset picked: %1: %2").arg(names.size()).arg(names.join(QStringLiteral(" | ")));
  if (logged != m_loggedPicked) {
    m_loggedPicked = logged;
    qDebug().noquote() << logged;
  }
}

void MaterialDatasetDialog::search(const QString& wanted) {
  try {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("material_dataset")},
                      {QStringLiteral("search"), wanted}};
    const QString region = m_region->currentData().toString();
    if (!region.isEmpty()) {
      query.insert(QStringLiteral("region"), region);
    }
    m_about = m_model.queryObject(query);
    m_entries = m_about.value(QStringLiteral("materials")).toArray();
  } catch (const std::exception& e) {
    m_entries = QJsonArray();
    m_details->setText(mitcad::modelMessage(e.what()));
  }
  // The picked ones the search still shows stay picked, the current one
  // current.
  const QStringList selected = chosenIds();
  const QTreeWidgetItem* currentRow = m_list->currentItem();
  const QString current = currentRow != nullptr ? currentRow->data(0, Qt::UserRole).toString() : QString();
  m_list->clear();
  QTreeWidgetItem* keep = nullptr;
  QList<QTreeWidgetItem*> kept;
  for (const QJsonValue& value : std::as_const(m_entries)) {
    const QJsonObject entry = value.toObject();
    auto* row = new QTreeWidgetItem(m_list, {text(entry, "name"), classTitle(text(entry, "class"))});
    row->setData(0, Qt::UserRole, text(entry, "id"));
    row->setToolTip(0, text(entry, "name"));
    if (text(entry, "id") == current) {
      keep = row;
    }
    if (selected.contains(text(entry, "id"))) {
      kept << row;
    }
  }
  m_list->setCurrentItem(keep);
  if (keep == nullptr) {
    // Another list is read from its start, not from where the last one was
    // scrolled to.
    m_list->scrollToTop();
  }
  m_list->clearSelection();
  for (QTreeWidgetItem* row : std::as_const(kept)) {
    row->setSelected(true);
  }
  showSelected();
  picked();
  if (!wanted.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Material dataset search: %1, %2 shown").arg(wanted).arg(m_entries.size());
    // Each row found with its class as the list shows it (mitcad#1552).
    for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
      const QTreeWidgetItem* row = m_list->topLevelItem(i);
      qDebug().noquote() << QStringLiteral("Material dataset row: %1 | %2").arg(row->text(0), row->text(1));
    }
  }
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void MaterialDatasetDialog::showSelected() {
  // The current one's values; Create follows what is picked (picked()).
  const QTreeWidgetItem* row = m_list->currentItem();
  const QString id = row != nullptr ? row->data(0, Qt::UserRole).toString() : QString();
  QJsonObject entry;
  for (const QJsonValue& value : std::as_const(m_entries)) {
    if (text(value.toObject(), "id") == id) {
      entry = value.toObject();
    }
  }
  if (entry.isEmpty()) {
    m_details->setText(tr("Pick a material and grade to see its values."));
    m_sources->clear();
    m_sources->hide();
    return;
  }
  // What each value is and the number of its source (mitcad#7235); none for
  // the entries that do not say.
  const QJsonObject notes = entry.value(QStringLiteral("values")).toObject();
  QStringList sources;
  const auto noted = [&notes, &sources](const QString& line, const QString& key) {
    const QJsonObject note = notes.value(key).toObject();
    const QString source = text(note, "source");
    if (note.isEmpty()) {
      return line;
    }
    if (!sources.contains(source)) {
      sources << source;
    }
    return QStringLiteral("%1 (%2) [%3]").arg(line, valueNoteText(note)).arg(sources.indexOf(source) + 1);
  };
  // Its values in the design's units; one not given says so.
  QStringList lines;
  const auto line = [&lines, &noted](const QString& name, const QJsonValue& value, const MaterialUnit& unit,
                                     const QString& key) {
    lines << (value.isDouble()
                  ? noted(QStringLiteral("%1: %2").arg(
                              name, sizeInOnePiece(materialValueText(unit.shown(value.toDouble())), unit.symbol)),
                          key)
                  : tr("%1: not given").arg(name));
  };
  line(tr("Density"), entry.value(QStringLiteral("density")), m_units.unit(QStringLiteral("density")),
       QStringLiteral("density"));
  const QJsonObject properties = entry.value(QStringLiteral("properties")).toObject();
  for (const QJsonValue& value : std::as_const(m_units.properties)) {
    const QJsonObject property = value.toObject();
    line(text(property, "name"), properties.value(text(property, "key")), m_units.unit(text(property, "quantity")),
         text(property, "key"));
  }
  // A curve's points (mitcad#3353; the dataset gives none).
  for (const QJsonValue& value : std::as_const(m_units.curves)) {
    const QJsonObject curve = value.toObject();
    MaterialUnit unit = m_units.unit(text(curve, "stress_quantity"));
    const QString symbol = std::exchange(unit.symbol, QString());
    const QString points = materialCurveText(properties.value(text(curve, "key")).toArray(), unit);
    lines << (points.isEmpty() ? tr("%1: not given").arg(text(curve, "name"))
                               : QStringLiteral("%1: %2").arg(text(curve, "name"), sizeInOnePiece(points, symbol)));
  }
  const QJsonObject filament = entry.value(QStringLiteral("filament")).toObject();
  if (!filament.isEmpty()) {
    for (const QJsonValue& value : std::as_const(m_units.printing)) {
      const QJsonObject setting = value.toObject();
      line(text(setting, "name"), filament.value(text(setting, "key")), m_units.unit(QStringLiteral("temperature")),
           QString());
    }
  }
  const QString reference = materialReferenceText(entry);
  if (!reference.isEmpty()) {
    lines << tr("Source: %1").arg(withSizesInOnePiece(reference));
  }
  m_details->setText(lines.join(QLatin1Char('\n')));
  QStringList sourceLines;
  for (qsizetype i = 0; i < sources.size(); ++i) {
    sourceLines << sourceLine(static_cast<int>(i) + 1, sources.at(i));
    lines << QStringLiteral("[%1] %2").arg(i + 1).arg(sources.at(i));
  }
  m_sources->setText(sourceLines.join(QStringLiteral("<br>")));
  m_sources->setVisible(!sourceLines.isEmpty());
  const QString logged =
      QStringLiteral("Material dataset selected: %1: %2").arg(text(entry, "name"), lines.join(QStringLiteral(" | ")));
  if (logged != m_loggedSelected) {
    m_loggedSelected = logged;
    qDebug().noquote() << logged;
  }
}

void MaterialDatasetDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  m_search->setFocus(Qt::OtherFocusReason);
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void MaterialDatasetDialog::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = mainWindowOf(this)->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](QWidget* widget, const QPoint& point) {
    const QPoint global = widget->mapToGlobal(point) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  QStringList lines;
  lines << QStringLiteral("Material dataset search at %1").arg(at(m_search, m_search->rect().center()));
  lines << QStringLiteral("Material dataset grades at %1").arg(at(m_region, m_region->rect().center()));
  lines << QStringLiteral("Material dataset create at %1").arg(at(m_create, m_create->rect().center()));
  lines << QStringLiteral("Material dataset select all at %1").arg(at(m_selectAll, m_selectAll->rect().center()));
  for (QTreeWidgetItemIterator it(m_list); *it != nullptr; ++it) {
    const QRect rect = m_list->visualItemRect(*it);
    if (rect.isValid() && m_list->viewport()->rect().contains(rect.center())) {
      lines << QStringLiteral("Material dataset item %1 at %2")
                   .arg((*it)->text(0), at(m_list->viewport(), QPoint(40, rect.center().y())));
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
