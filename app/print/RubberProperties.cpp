// SPDX-License-Identifier: MIT
#include "RubberProperties.hpp"

#include <exception>

#include <QComboBox>
#include <QFont>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRect>
#include <QSignalBlocker>
#include <QStandardItemModel>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoteRow.hpp"
#include "../framework/Numbers.hpp"
#include "../platform/MacDialogs.hpp"
#include "../simulate/SimulationResults.hpp"

namespace mitcad {
namespace {

// A choice on a page that scrolls: the wheel over it scrolls the page and
// never takes a material's law away.
class PageChoice : public QComboBox {
public:
  using QComboBox::QComboBox;

protected:
  void wheelEvent(QWheelEvent* event) override { event->ignore(); }
};

const char* const kNeoHookean = "neo_hookean";

} // namespace

RubberBox::RubberBox(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("materialRubber"));
  m_form = new QFormLayout(this);
  m_form->setContentsMargins(0, 8, 0, 0);
  auto* heading = new QLabel(tr("Rubber"));
  QFont bold = heading->font();
  bold.setBold(true);
  heading->setFont(bold);
  m_form->addRow(heading);

  m_law = new PageChoice;
  m_law->setObjectName(QStringLiteral("rubberLaw"));
  m_law->addItem(tr("Not a rubber"), QString());
  for (const char* law : {kNeoHookean, "mooney_rivlin", "yeoh"}) {
    const QString id = QString::fromLatin1(law);
    m_law->addItem(rubberLawName(id), id);
  }
  // Each control's accessible name is its visible label (docs/ui/words.md).
  m_lawLabel = new QLabel(tr("Law"));
  m_law->setAccessibleName(m_lawLabel->text());
  m_law->setFixedWidth(236);
  m_form->addRow(m_lawLabel, m_law);

  m_source = new PageChoice;
  m_source->setObjectName(QStringLiteral("rubberSource"));
  m_source->addItem(tr("Constants"), QStringLiteral("constants"));
  m_source->addItem(tr("Tensile test curve"), QStringLiteral("curve"));
  m_source->addItem(tr("Shore A hardness"), QStringLiteral("shore_a"));
  const QString givenBy = tr("Given by");
  m_source->setAccessibleName(givenBy);
  m_source->setToolTip(tr("Where the law's constants come from"));
  m_source->setFixedWidth(236);
  m_form->addRow(givenBy, m_source);

  const auto addField = [this](const char* key, const QString& name, bool stress, const QString& tooltip) {
    Field field;
    field.key = QString::fromLatin1(key);
    field.name = name;
    field.stress = stress;
    field.row = new QWidget;
    auto* row = new QHBoxLayout(field.row);
    row->setContentsMargins(0, 0, 0, 0);
    // The same widths as the fields of the groups above.
    field.edit = new QLineEdit;
    field.edit->setObjectName(QStringLiteral("rubber_") + field.key);
    field.edit->setAccessibleName(name);
    field.edit->setToolTip(tooltip);
    field.edit->setPlaceholderText(tr("Not given"));
    field.edit->setFixedWidth(150);
    row->addWidget(field.edit);
    field.unit = new QLabel;
    field.unit->setFixedWidth(80);
    row->addWidget(field.unit);
    row->addStretch(1);
    m_form->addRow(name, field.row);
    const int index = static_cast<int>(m_fields.size());
    connect(field.edit, &QLineEdit::editingFinished, this, [this, index] { finish(index); });
    m_fields.append(field);
  };
  const QString constant = tr("A constant of the law, from the supplier or a test");
  for (const char* key : {"c10", "c01", "c20", "c30"}) {
    addField(key, rubberConstantName(QString::fromLatin1(key)), true, constant);
  }
  addField("shore_a", tr("Shore A hardness"), false, tr("The hardness on the Shore A scale, from 20 to 95"));

  // A tensile test's points, as the stress–strain curve's table.
  m_curveBox = new QWidget;
  auto* column = new QVBoxLayout(m_curveBox);
  column->setContentsMargins(0, 0, 0, 0);
  m_curve = new QTableWidget(0, 2);
  m_curve->setObjectName(QStringLiteral("rubberCurve"));
  const QString measuredPoints = tr("Measured points");
  m_curve->setAccessibleName(measuredPoints);
  m_curve->setToolTip(tr("The length over the undeformed length, and the force over the undeformed section"));
  m_curve->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
  mac::styleListTable(m_curve);
  m_curve->setSelectionMode(QAbstractItemView::SingleSelection);
  m_curve->setFixedWidth(236);
  m_curve->setFixedHeight(150);
  column->addWidget(m_curve);
  auto* buttons = new QHBoxLayout;
  m_add = new QPushButton(tr("Add Point"));
  m_add->setObjectName(QStringLiteral("rubberCurveAdd"));
  m_add->setToolTip(tr("Add a point after the current one"));
  m_remove = new QPushButton(tr("Remove Point"));
  m_remove->setObjectName(QStringLiteral("rubberCurveRemove"));
  m_remove->setToolTip(tr("Remove the current point"));
  for (QPushButton* button : {m_add, m_remove}) {
    button->setAutoDefault(false);
    buttons->addWidget(button);
  }
  buttons->addStretch(1);
  column->addLayout(buttons);
  m_form->addRow(measuredPoints, m_curveBox);

  addField("max_stretch", tr("Largest stretch"), false,
           tr("How far the constants hold, as the length over the undeformed length; a study warns past it"));
  addField("bulk_modulus", tr("Bulk modulus"), true,
           tr("How hard it is to press the volume smaller; when empty it follows from Poisson's ratio"));

  m_result = new NoteRow;
  m_result->setObjectName(QStringLiteral("rubberResult"));
  m_result->setMaximumWidth(460);
  m_form->addRow(m_result);

  connect(m_law, &QComboBox::activated, this, [this] { lawChosen(); });
  connect(m_source, &QComboBox::activated, this, [this] { sourceChosen(); });
  connect(m_curve, &QTableWidget::itemChanged, this, [this] { curveEdited(); });
  connect(m_add, &QPushButton::clicked, this, [this] {
    const int row = m_curve->currentRow() >= 0 ? m_curve->currentRow() + 1 : m_curve->rowCount();
    {
      const QSignalBlocker quiet(m_curve);
      m_curve->insertRow(row);
      m_curve->setItem(row, 0, new QTableWidgetItem);
      m_curve->setItem(row, 1, new QTableWidgetItem);
    }
    m_curve->setCurrentCell(row, 0);
    m_curve->setFocus(Qt::OtherFocusReason);
    m_curve->editItem(m_curve->item(row, 0));
  });
  connect(m_remove, &QPushButton::clicked, this, [this] {
    const int row = m_curve->currentRow() >= 0 ? m_curve->currentRow() : m_curve->rowCount() - 1;
    if (row >= 0) {
      m_curve->removeRow(row);
      curveEdited();
    }
  });
  showDraft();
}

QStringList RubberBox::searchNames() {
  return {tr("Rubber"),          tr("Rubber law"),   tr("Shore A hardness"), tr("Tensile test curve"),
          tr("Measured points"), tr("Largest stretch"), tr("Bulk modulus"),     rubberLawName(QStringLiteral("neo_hookean")),
          rubberLawName(QStringLiteral("mooney_rivlin")), rubberLawName(QStringLiteral("yeoh"))};
}

bool RubberBox::matches(const QString& search) {
  const QStringList names = searchNames();
  for (const QString& name : names) {
    if (name.contains(search, Qt::CaseInsensitive)) {
      return true;
    }
  }
  return false;
}

void RubberBox::setLabelWidth(int width) { m_lawLabel->setMinimumWidth(width); }

void RubberBox::setUnits(const MaterialUnits& units) {
  m_units = units;
  // The points again in the new unit.
  m_curveShown.reset();
}

void RubberBox::setRubber(const QString& id, const QJsonObject& properties, bool editable) {
  const QJsonObject rubber = properties.value(QStringLiteral("rubber")).toObject();
  const bool kept = id == m_id && (rubber == m_stored || (m_sent && rubber == *m_sent));
  m_id = id;
  m_stored = rubber;
  m_sent.reset();
  m_poissonsRatio = properties.value(QStringLiteral("poissons_ratio"));
  m_editable = editable;
  if (!kept) {
    m_draft = RubberDraft::of(rubber);
    m_curveShown.reset();
  }
  showDraft();
  showFit();
}

void RubberBox::showDraft() {
  const bool rubber = m_draft.isRubber();
  const bool hardness = rubber && m_draft.source == QStringLiteral("shore_a");
  const bool curve = rubber && m_draft.source == QStringLiteral("curve");
  m_law->setCurrentIndex(m_law->findData(m_draft.law));
  m_law->setEnabled(m_editable);
  m_law->setToolTip(hardness ? tr("A Shore A hardness gives one constant, so the law is Neo-Hookean")
                             : tr("How the material resists being stretched; nonlinear studies follow it"));
  if (auto* laws = qobject_cast<QStandardItemModel*>(m_law->model())) {
    for (int row = 1; row < laws->rowCount(); ++row) {
      laws->item(row)->setEnabled(!hardness || m_law->itemData(row).toString() == QLatin1String(kNeoHookean));
    }
  }
  m_source->setCurrentIndex(m_source->findData(m_draft.source));
  m_source->setEnabled(m_editable);
  m_form->setRowVisible(m_source, rubber);
  const QStringList keys = m_draft.fields();
  for (Field& field : m_fields) {
    m_form->setRowVisible(field.row, keys.contains(field.key));
    showField(field);
  }
  m_form->setRowVisible(m_curveBox, curve);
  if (curve) {
    fillCurve();
  }
  m_curve->setEditTriggers(m_editable ? QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                                            QAbstractItemView::AnyKeyPressed | QAbstractItemView::SelectedClicked
                                      : QAbstractItemView::EditTriggers(QAbstractItemView::NoEditTriggers));
  m_add->setVisible(m_editable);
  m_remove->setVisible(m_editable);
  m_form->setRowVisible(m_result, rubber);
  emit fieldsChanged();
}

void RubberBox::showField(Field& field) {
  const auto value = m_draft.values.constFind(field.key);
  const MaterialUnit unit = field.stress ? stressUnit() : MaterialUnit{};
  if (!field.edit->hasFocus() || !field.edit->isModified()) {
    field.edit->setText(value == m_draft.values.constEnd() ? QString() : materialValueText(unit.shown(value.value())));
    field.edit->setModified(false);
  }
  field.edit->setReadOnly(!m_editable);
  field.unit->setText(unit.symbol);
}

void RubberBox::fillCurve() {
  const MaterialUnit unit = stressUnit();
  m_curve->setHorizontalHeaderLabels({tr("Stretch"), tr("Nominal stress (%1)").arg(unit.symbol)});
  if (m_curveShown && *m_curveShown == m_draft.curve) {
    return;
  }
  m_curveShown = m_draft.curve;
  const QSignalBlocker quiet(m_curve);
  m_curve->setRowCount(0);
  for (const QJsonValue& value : std::as_const(m_draft.curve)) {
    const QJsonArray point = value.toArray();
    const int row = m_curve->rowCount();
    m_curve->insertRow(row);
    m_curve->setItem(row, 0, new QTableWidgetItem(materialValueText(point.at(0).toDouble())));
    m_curve->setItem(row, 1, new QTableWidgetItem(materialValueText(unit.shown(point.at(1).toDouble()))));
  }
}

void RubberBox::lawChosen() {
  const QString law = m_law->currentData().toString();
  if (!m_editable || law == m_draft.law) {
    return;
  }
  m_draft.law = law;
  // A hardness kept from before gives the neo-Hookean law only.
  if (!law.isEmpty() && law != QLatin1String(kNeoHookean) && m_draft.source == QStringLiteral("shore_a")) {
    m_draft.source = QStringLiteral("constants");
  }
  draftChanged();
}

void RubberBox::sourceChosen() {
  const QString source = m_source->currentData().toString();
  if (!m_editable || source == m_draft.source) {
    return;
  }
  m_draft.source = source;
  if (source == QStringLiteral("shore_a")) {
    m_draft.law = QString::fromLatin1(kNeoHookean);
  }
  draftChanged();
}

void RubberBox::finish(int index) {
  if (index < 0 || index >= m_fields.size() || !m_editable) {
    return;
  }
  const Field& field = m_fields.at(index);
  const MaterialUnit unit = field.stress ? stressUnit() : MaterialUnit{};
  const auto value = m_draft.values.constFind(field.key);
  const QString shown =
      value == m_draft.values.constEnd() ? QString() : materialValueText(unit.shown(value.value()));
  const QString typed = field.edit->text().trimmed();
  if (typed == shown) {
    return;
  }
  if (typed.isEmpty()) {
    m_draft.values.remove(field.key);
  } else {
    const std::optional<double> number = parsePlainNumber(typed);
    if (!number) {
      field.edit->setText(shown);
      setError(tr("%1: use a number, or leave it empty when it is not given.").arg(field.name));
      return;
    }
    m_draft.values.insert(field.key, unit.model(*number));
  }
  field.edit->setModified(false);
  draftChanged();
}

void RubberBox::curveEdited() {
  if (!m_editable) {
    return;
  }
  const MaterialUnit unit = stressUnit();
  QJsonArray points;
  for (int row = 0; row < m_curve->rowCount(); ++row) {
    const auto cell = [this, row](int column) {
      const QTableWidgetItem* item = m_curve->item(row, column);
      return item != nullptr ? item->text().trimmed() : QString();
    };
    const QString stretchText = cell(0);
    const QString stressText = cell(1);
    if (stretchText.isEmpty() && stressText.isEmpty()) {
      continue; // an empty row is no point
    }
    if (stretchText.isEmpty() || stressText.isEmpty()) {
      return; // waits for its other value
    }
    const std::optional<double> stretch = parsePlainNumber(stretchText);
    const std::optional<double> stress = parsePlainNumber(stressText);
    if (!stretch || !stress) {
      setError(tr("Measured points: use a number for both values of point %1.").arg(row + 1));
      return;
    }
    points.append(QJsonArray{*stretch, unit.model(*stress)});
  }
  if (points == m_draft.curve) {
    showFit(); // a refused cell is right again
    return;
  }
  m_draft.curve = points;
  m_curveShown = points;
  draftChanged();
}

void RubberBox::draftChanged() {
  showDraft();
  if (!showFit()) {
    return;
  }
  const QJsonObject rubber = m_draft.rubber();
  if (rubber == m_stored) {
    return;
  }
  m_sent = rubber;
  emit changeRequested(
      {{QStringLiteral("properties"),
        QJsonObject{{QStringLiteral("rubber"), rubber.isEmpty() ? QJsonValue() : QJsonValue(rubber)}}}},
      rubber.isEmpty() ? QStringLiteral("rubber = not given")
                       : QStringLiteral("rubber = %1, %2").arg(m_draft.law, m_draft.source));
}

bool RubberBox::showFit() {
  if (!m_draft.isRubber()) {
    m_result->setChart(NoteChart());
    m_result->setNote(QString(), {});
    if (!m_logged.isEmpty()) {
      log(QStringLiteral("Material rubber: not a rubber"));
    }
    return true;
  }
  const QString missing = m_draft.missing();
  if (!missing.isEmpty()) {
    m_result->setChart(NoteChart());
    // What the material has stays until the new values are whole.
    m_result->setNote(m_stored.isEmpty()
                          ? missing
                          : missing + QLatin1Char('\n') + tr("The material keeps its earlier values until then."),
                      {});
    log(QStringLiteral("Material rubber: missing: %1").arg(missing));
    return false;
  }
  if (!m_query) {
    return false;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("rubber_fit")},
                    {QStringLiteral("rubber"), m_draft.rubber()},
                    {QStringLiteral("units"), m_units.system}};
  if (m_poissonsRatio.isDouble()) {
    query.insert(QStringLiteral("poissons_ratio"), m_poissonsRatio);
  }
  QJsonObject fit;
  try {
    fit = m_query(query);
  } catch (const std::exception& e) {
    setError(errorText(e));
    return false;
  }
  const QStringList lines = rubberFitLines(fit);
  const QString estimate =
      rubberEstimateWarning(fit, modelMessage(fit.value(QStringLiteral("estimate_source")).toString()));
  const NoteChart chart = rubberFitChart(fit);
  m_result->setNote(lines.join(QLatin1Char('\n')), {}, {}, false, estimate, NoticeLevel::Warning);
  m_result->setChart(chart);
  QString line = QStringLiteral("Material rubber: %1, %2: %3")
                     .arg(m_draft.law, m_draft.source, simulate::loggedText(lines.join(QStringLiteral("; "))));
  if (!estimate.isEmpty()) {
    line += QStringLiteral(" (warning: %1)").arg(estimate);
  }
  if (!chart.isEmpty()) {
    line += QStringLiteral("\nMaterial rubber chart: %1").arg(chartLog(chart));
  }
  log(line);
  return true;
}

void RubberBox::setError(const QString& message) {
  m_result->setChart(NoteChart());
  m_result->setNote(QString(), {}, {}, false, message, NoticeLevel::Error);
  log(QStringLiteral("Material rubber: refused: %1").arg(message));
}

void RubberBox::log(const QString& line) {
  if (line == m_logged) {
    return;
  }
  m_logged = line;
  const QStringList parts = line.split(QLatin1Char('\n'));
  for (const QString& part : parts) {
    qDebug().noquote() << part;
  }
}

QStringList RubberBox::places(const QString& prefix,
                              const std::function<QString(QWidget*, const QPoint&)>& at) const {
  QStringList lines;
  const auto place = [&](const QString& name, QWidget* widget) {
    if (widget->isVisibleTo(window())) {
      lines << QStringLiteral("%1 rubber %2 at %3").arg(prefix, name, at(widget, widget->rect().center()));
    }
  };
  place(QStringLiteral("law"), m_law);
  place(QStringLiteral("source"), m_source);
  for (const Field& field : m_fields) {
    place(field.key, field.edit);
  }
  place(QStringLiteral("add"), m_add);
  place(QStringLiteral("remove"), m_remove);
  return lines;
}

} // namespace mitcad
