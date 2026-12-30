// SPDX-License-Identifier: MIT
#include "PlacingOptions.hpp"

#include <utility>

#include <QJsonArray>
#include <QLabel>
#include <QMoveEvent>
#include <QPoint>
#include <QPushButton>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QShowEvent>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../forms/ParameterForm.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/PanelIcons.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "OptionChooser.hpp"
#include "PartRegions.hpp"
#include "RowDetails.hpp"
#include "SupplierPartsDialog.hpp"
#include "../framework/InputTurn.hpp"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// Whether a table gives anything to choose: options of its own, or more
// than one row (or the old form's selectors).
bool offersChoice(const QJsonObject& table) {
  return !table.value(QStringLiteral("options")).toArray().isEmpty() ||
         !table.value(QStringLiteral("selectors")).toArray().isEmpty() ||
         table.value(QStringLiteral("rows")).toArray().size() > 1;
}

} // namespace

PlacingOptions::PlacingOptions(JsonRunner formQuery, JsonRunner libraryRun, const Start& start, QWidget* parent)
    : QWidget(parent), m_formQuery(std::move(formQuery)), m_libraryRun(std::move(libraryRun)),
      m_name(QStringLiteral("%1/%2").arg(text(start.library, "id"), text(start.library, "component"))),
      m_library{{QStringLiteral("id"), text(start.library, "id")},
                {QStringLiteral("url"), text(start.library, "url")},
                {QStringLiteral("rev"), text(start.library, "rev")},
                {QStringLiteral("component"), text(start.library, "component")}},
      m_component(start.component), m_suppliers(start.suppliers), m_supplierFilter(start.supplierFilter) {
  setObjectName(QStringLiteral("placingOptions"));
  m_box = new QVBoxLayout(this);
  m_box->setContentsMargins(0, 0, 0, 0);
  m_placesTimer.setSingleShot(true);
  m_placesTimer.setInterval(100);
  connect(&m_placesTimer, &QTimer::timeout, this, [this] { logPlaces(); });
  TestSync::watch(&m_placesTimer);
  if (!buildForm(start)) {
    buildChooser(start);
  }
  // The size's designation (mitcad#949) and its suppliers' articles behind
  // a button that opens their table (mitcad#979).
  m_designation = new QLabel;
  m_designation->setObjectName(QStringLiteral("placingDesignation"));
  m_designation->setWordWrap(true);
  m_designation->setTextFormat(Qt::RichText);
  m_designation->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_designation->hide();
  m_box->addWidget(m_designation);
  m_supplierButton = makeSupplierPartsButton();
  m_box->addWidget(m_supplierButton, 0, Qt::AlignLeft);
  connect(m_supplierButton, &QPushButton::clicked, this, [this] {
    m_supplierRequest.firstSupplier = m_chooser != nullptr ? m_chooser->rowFilter().supplier : m_supplierFilter;
    showSupplierParts(this, m_supplierRequest);
  });
  m_shownFor = choice();
  showDetails();
  if (!hasContent()) {
    qInfo().noquote() << QStringLiteral("Placing options of %1: none").arg(m_name);
  }
}

bool PlacingOptions::buildForm(const Start& start) {
  if (!m_formQuery) {
    return false;
  }
  // Where it was left, else the size that came with the choice.
  m_edit.library = m_library;
  m_edit.config = start.formConfig.isEmpty() ? text(start.library, "config") : start.formConfig;
  m_edit.values = start.formValues;
  // The form first in its row, so that the values go as the constants of
  // its fields (a choice's text quoted).
  componentform::LibraryEdit row = m_edit;
  row.values = QJsonObject();
  QJsonObject answer = askForm(row, nullptr);
  if (componentform::failed(answer)) {
    qInfo().noquote() << QStringLiteral("Placing options form not read: %1")
                             .arg(logname::text(componentform::failure(answer)));
    return false;
  }
  const forms::Form shown = forms::readForm(answer);
  if (answer.isEmpty() || shown.isEmpty()) {
    return false;
  }
  if (!m_edit.values.isEmpty()) {
    const QJsonObject tried = askForm(m_edit, &shown);
    if (componentform::failed(tried)) {
      qInfo().noquote() << QStringLiteral("Placing options refused: %1")
                               .arg(logname::text(componentform::failure(tried)));
      m_edit.values = QJsonObject();
    } else {
      answer = tried;
      componentform::takeMoves(m_edit, tried);
    }
  }
  m_form = new ParameterForm([this](const QJsonObject& command) {
    // Out of the control's own handling: the form is made again.
    m_pending.append(command);
    afterEventWhenReadable(this, [this] { takePending(); });
  });
  m_form->setObjectName(QStringLiteral("placingOptionsForm"));
  markPanelIcons(m_form); // its icons at the panel's size (mitcad#7665)
  // A tool card is narrow: the compact form (docs/ui-conventions.md, "A
  // parameter form").
  m_form->setCompact(true);
  m_form->setDesignationOnly(true); // mitcad#6920
  connect(m_form, &ParameterForm::layoutChanged, this, &PlacingOptions::placesLater);
  m_box->addWidget(m_form);
  m_formAnswer = answer;
  m_form->setForm(answer);
  qInfo().noquote() << QStringLiteral("Placing options form of %1").arg(m_name);
  return true;
}

void PlacingOptions::buildChooser(const Start& start) {
  QJsonObject table = m_component.value(QStringLiteral("configurations")).toObject();
  if (!offersChoice(table)) {
    return;
  }
  // Its standards in the component's order (mitcad#949).
  table.insert(QStringLiteral("standards"), m_component.value(QStringLiteral("standards")));
  m_chooser = new OptionChooser;
  m_chooser->setObjectName(QStringLiteral("placingOptionsChooser"));
  m_chooser->setLogName(QStringLiteral("Placing options"));
  m_chooser->setOptionsQuery(libraryOptionsQuery(m_libraryRun, text(m_library, "url"), text(m_library, "id"),
                                                 text(m_library, "rev"), text(m_library, "component"),
                                                 [this] { return m_chooser->standard(); }));
  // A component cut to length (mitcad#1950): its length an option, its
  // stock lengths offered above it.
  const QJsonObject cutLength =
      m_component.value(QStringLiteral("build")).toObject().value(QStringLiteral("length")).toObject();
  QStringList stockLengths;
  for (const QJsonValue& stock : cutLength.value(QStringLiteral("stock")).toArray()) {
    stockLengths << (stock.isDouble() ? QString::number(stock.toDouble(), 'g', 12) : stock.toString());
  }
  m_chooser->setStockOption(text(cutLength, "parameter"), stockLengths);
  m_chooser->setSupplierFilter(m_supplierFilter, false);
  m_chooser->setTable(table, text(start.library, "config"), start.parameters);
  m_box->addWidget(m_chooser);
  // Before rowChanged and optionsChanged: what the user sets (mitcad#6920).
  connect(m_chooser, &OptionChooser::optionSet, this,
          [this](const QString& option) { emit optionSet(option, true); });
  connect(m_chooser, &OptionChooser::rowChanged, this, &PlacingOptions::chosen);
  connect(m_chooser, &OptionChooser::optionsChanged, this, &PlacingOptions::chosen);
  connect(m_chooser, &OptionChooser::filterChanged, this, &PlacingOptions::chosen);
  qInfo().noquote() << QStringLiteral("Placing options of %1: %2").arg(m_name, m_chooser->summary());
}

bool PlacingOptions::hasContent() const {
  return m_form != nullptr || m_chooser != nullptr || !m_designation->isHidden() || !m_supplierButton->isHidden();
}

QJsonObject PlacingOptions::choice() const {
  return {{QStringLiteral("config"), config()},
          {QStringLiteral("standard"), standard()},
          {QStringLiteral("parameters"), parameters()}};
}

void PlacingOptions::chosen() {
  const QJsonObject now = choice();
  if (now == m_shownFor) {
    return;
  }
  m_shownFor = now;
  showDetails();
  placesLater();
  emit changed();
}

void PlacingOptions::showDetails() {
  RowDetailsRequest request;
  request.library = m_library;
  request.name = text(m_component, "name");
  request.row = m_form != nullptr ? m_form->form().row : config();
  request.standard = standard();
  if (m_form != nullptr) {
    request.values = m_edit.values;
  } else if (m_chooser != nullptr && m_chooser->isOpen()) {
    request.values = m_chooser->parameters();
  }
  request.component = m_component;
  request.suppliers = m_suppliers;
  const QJsonArray rows =
      m_component.value(QStringLiteral("configurations")).toObject().value(QStringLiteral("rows")).toArray();
  for (const QJsonValue& value : rows) {
    if (!request.row.isEmpty() && text(value.toObject(), "name") == request.row) {
      request.tableRow = value.toObject();
    }
  }
  const RowDetails details = rowDetails(m_libraryRun, request);
  if (details.configured.contains(QStringLiteral("modeled_threads"))) {
    m_offersThreads = details.configured.value(QStringLiteral("modeled_threads")).isBool(); // the size's own
  }
  // Once on the card (mitcad#7050): not again where the form shows it, under
  // its fields or in one of them.
  const bool ownLine = !details.designation.isEmpty() &&
                       (m_form == nullptr || !forms::cardShowsDesignation(m_form->form(), details.designation));
  if (ownLine) {
    m_designation->setText(tr("<b>Designation:</b> %1").arg(details.designation.toHtmlEscaped()));
  } else {
    m_designation->clear();
  }
  m_designation->setVisible(ownLine);
  m_supplierRequest = details.supplier;
  setSupplierPartsCount(m_supplierButton, details.supplier.parts.size());
  if (!details.log.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Placing options %1").arg(details.log);
  }
}

QString PlacingOptions::config() const {
  if (m_form != nullptr) {
    return componentform::insertConfig(m_edit, m_form->form());
  }
  if (m_chooser != nullptr) {
    return m_chooser->row();
  }
  // A table of one row: nothing to choose, the component is that size.
  const QJsonArray rows =
      m_component.value(QStringLiteral("configurations")).toObject().value(QStringLiteral("rows")).toArray();
  return rows.size() == 1 ? text(rows.first().toObject(), "name") : QString();
}

QString PlacingOptions::standard() const {
  // The user's own choice, else the name of their region.
  const QString chosen = m_chooser != nullptr ? m_chooser->standard() : QString();
  return chosen.isEmpty() ? regionStandard(m_form != nullptr ? m_form->form().row : config()) : chosen;
}

QString PlacingOptions::regionStandard(const QString& row) const {
  return regionStandardOfRow(m_component, row, savedStandards());
}

QJsonObject PlacingOptions::askForm(componentform::LibraryEdit& edit, const forms::Form* form) const {
  return componentform::askForm(edit, form, m_formQuery, [this](const QString& row) { return regionStandard(row); });
}

QJsonObject PlacingOptions::parameters() const {
  if (m_form != nullptr) {
    return componentform::insertParameters(m_edit, m_form->form());
  }
  return m_chooser != nullptr && m_chooser->isOpen() ? m_chooser->parameters() : QJsonObject();
}

QString PlacingOptions::summary() const {
  if (m_chooser != nullptr) {
    return m_chooser->summary();
  }
  QStringList values;
  const QJsonObject made = parameters();
  for (auto it = made.constBegin(); it != made.constEnd(); ++it) {
    values << QStringLiteral("%1 = %2").arg(it.key(), it.value().toString());
  }
  const QString row = config();
  return QStringLiteral("%1 (%2)").arg(values.isEmpty() ? QStringLiteral("the row's values")
                                                        : values.join(QStringLiteral(", ")),
                                       row.isEmpty() ? QStringLiteral("no row") : QStringLiteral("row %1").arg(row));
}

void PlacingOptions::takePending() {
  bool taken = false;
  while (!m_pending.isEmpty() && m_form != nullptr) {
    const QJsonObject command = m_pending.takeFirst();
    const componentform::LibraryEdit before = m_edit;
    if (!componentform::take(m_edit, command)) {
      continue;
    }
    const QJsonObject answer = askForm(m_edit, &m_form->form());
    if (componentform::failed(answer)) {
      // Not taken: the values the form had, the reason in words.
      const QString message = componentform::failure(answer);
      qInfo().noquote() << QStringLiteral("Placing options refused: %1").arg(logname::text(message));
      m_edit = before;
      m_form->setForm(m_formAnswer);
      m_form->showRefusal(triedValuesRefused(message));
      continue;
    }
    componentform::takeMoves(m_edit, answer);
    const componentform::ByHand set = componentform::byHand(command, m_form->form(), forms::readForm(answer));
    m_formAnswer = answer;
    m_form->setForm(answer);
    m_form->showResult(answer);
    for (const QString& option : set.reset) {
      emit optionSet(option, false);
    }
    for (const QString& option : set.set) {
      emit optionSet(option, true);
    }
    qInfo().noquote() << QStringLiteral("Placing options tried: %1").arg(summary());
    taken = true;
  }
  if (taken) {
    chosen();
  }
}

bool PlacingOptions::takeEdits() {
  const QString row = config();
  const QJsonObject values = parameters();
  // A field typed in: leaving it sends its edit (a form's later, out of
  // the field's own handling, taken here at once).
  if (QWidget* focused = focusWidget(); focused != nullptr && isAncestorOf(focused)) {
    focused->clearFocus();
  }
  takePending();
  return config() != row || parameters() != values;
}

bool PlacingOptions::showSize(const QJsonObject& size) {
  if (m_chooser != nullptr) {
    if (!m_chooser->showSize(size)) {
      return false;
    }
  } else {
    // An edit not taken yet comes first: the preview after it chooses again.
    if (m_form == nullptr || !m_pending.isEmpty()) {
      return false;
    }
    const componentform::LibraryEdit before = m_edit;
    if (!componentform::takeSize(m_edit, m_form->form(), size)) {
      return false;
    }
    const QJsonObject answer = askForm(m_edit, &m_form->form());
    if (componentform::failed(answer)) {
      qInfo().noquote() << QStringLiteral("Placing options: the hole's size not shown: %1")
                               .arg(logname::text(componentform::failure(answer)));
      m_edit = before;
      return false;
    }
    m_formAnswer = answer;
    m_form->setForm(answer);
  }
  // Its designation and articles (mitcad#6923), with no changed(): the
  // preview has the size already.
  m_shownFor = choice();
  showDetails();
  placesLater();
  return true;
}

void PlacingOptions::placesLater() {
  if (isVisible()) {
    m_placesTimer.start();
  }
}

void PlacingOptions::logPlaces() const {
  if (!uiPlacesLogged() || !isVisible()) {
    return;
  }
  if (m_form != nullptr) {
    m_form->logPlaces(window());
  }
  if (m_chooser != nullptr) {
    m_chooser->logPlaces();
  }
  if (m_supplierButton->isVisible()) {
    const QPoint at = window()->mapFromGlobal(m_supplierButton->mapToGlobal(m_supplierButton->rect().center()));
    qDebug().noquote() << QStringLiteral("Placing options articles at %1,%2").arg(at.x()).arg(at.y());
  }
}

void PlacingOptions::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  // The panel's page scrolls under a card lower than its rows (the Floating
  // layout's), which moves them with no move event here.
  for (QWidget* above = parentWidget(); above != nullptr; above = above->parentWidget()) {
    if (const auto* area = qobject_cast<QScrollArea*>(above)) {
      const QScrollBar* bar = area->verticalScrollBar();
      connect(bar, &QScrollBar::valueChanged, this, &PlacingOptions::placesLater, Qt::UniqueConnection);
      connect(bar, &QScrollBar::rangeChanged, this, &PlacingOptions::placesLater, Qt::UniqueConnection);
      break;
    }
  }
  placesLater();
}

void PlacingOptions::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  placesLater();
}

void PlacingOptions::moveEvent(QMoveEvent* event) {
  QWidget::moveEvent(event);
  placesLater();
}

} // namespace mitcad
