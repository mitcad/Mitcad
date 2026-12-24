// SPDX-License-Identifier: MIT
#include "PlacingOptions.hpp"

#include <utility>

#include <QJsonArray>
#include <QShowEvent>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../forms/ParameterForm.hpp"
#include "../framework/TestSync.hpp"
#include "OptionChooser.hpp"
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
    : QWidget(parent), m_formQuery(std::move(formQuery)),
      m_component(QStringLiteral("%1/%2").arg(text(start.library, "id"), text(start.library, "component"))) {
  setObjectName(QStringLiteral("placingOptions"));
  auto* box = new QVBoxLayout(this);
  box->setContentsMargins(0, 0, 0, 0);
  m_placesTimer.setSingleShot(true);
  m_placesTimer.setInterval(100);
  connect(&m_placesTimer, &QTimer::timeout, this, [this] {
    if (m_form != nullptr && isVisible()) {
      m_form->logPlaces(window());
    }
  });
  TestSync::watch(&m_placesTimer);

  // A design with a form (mitcad#2691): where the picker left it.
  m_edit.library = {{QStringLiteral("id"), text(start.library, "id")},
                    {QStringLiteral("url"), text(start.library, "url")},
                    {QStringLiteral("rev"), text(start.library, "rev")},
                    {QStringLiteral("component"), text(start.library, "component")}};
  m_edit.config = start.formConfig;
  m_edit.values = start.formValues;
  QJsonObject answer;
  if (m_formQuery) {
    // The form first in its row, so that the picker's values go as the
    // constants of its fields (a choice's text quoted).
    componentform::LibraryEdit row = m_edit;
    row.values = QJsonObject();
    answer = m_formQuery(componentform::libraryFormQuery(row));
    if (componentform::failed(answer)) {
      qInfo().noquote() << QStringLiteral("Placing options form not read: %1").arg(componentform::failure(answer));
    } else if (!m_edit.values.isEmpty()) {
      const forms::Form shown = forms::readForm(answer);
      const QJsonObject tried = m_formQuery(componentform::libraryFormQuery(m_edit, &shown));
      if (componentform::failed(tried)) {
        qInfo().noquote() << QStringLiteral("Placing options refused: %1").arg(componentform::failure(tried));
        m_edit.values = QJsonObject();
      } else {
        answer = tried;
        componentform::takeMoves(m_edit, tried);
      }
    }
  }
  if (!answer.isEmpty() && !componentform::failed(answer) && !forms::readForm(answer).isEmpty()) {
    m_form = new ParameterForm([this](const QJsonObject& command) {
      // Out of the control's own handling: the form is made again.
      m_pending.append(command);
      afterEventWhenReadable(this, [this] { takePending(); });
    });
    m_form->setObjectName(QStringLiteral("placingOptionsForm"));
    // A tool card is narrow: the compact form (docs/ui-conventions.md, "A
    // parameter form").
    m_form->setCompact(true);
    connect(m_form, &ParameterForm::layoutChanged, this, &PlacingOptions::placesLater);
    box->addWidget(m_form);
    m_formAnswer = answer;
    m_form->setForm(answer);
    qInfo().noquote() << QStringLiteral("Placing options form of %1").arg(m_component);
    return;
  }
  // Else a table's choosers (mitcad#810), from the picker's row and options.
  if (!offersChoice(start.table)) {
    return;
  }
  m_chooser = new OptionChooser;
  m_chooser->setObjectName(QStringLiteral("placingOptionsChooser"));
  m_chooser->setLogName(QStringLiteral("Placing options"));
  m_chooser->setOptionsQuery(libraryOptionsQuery(libraryRun, text(start.library, "url"), text(start.library, "id"),
                                                 text(start.library, "rev"), text(start.library, "component")));
  m_chooser->setTable(start.table, text(start.library, "config"), start.parameters);
  box->addWidget(m_chooser);
  connect(m_chooser, &OptionChooser::rowChanged, this, &PlacingOptions::changed);
  connect(m_chooser, &OptionChooser::optionsChanged, this, &PlacingOptions::changed);
  qInfo().noquote() << QStringLiteral("Placing options of %1: %2").arg(m_component, m_chooser->summary());
}

QString PlacingOptions::config() const {
  if (m_form != nullptr) {
    return componentform::insertConfig(m_edit, m_form->form());
  }
  return m_chooser != nullptr ? m_chooser->row() : QString();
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
    const QJsonObject answer = m_formQuery(componentform::libraryFormQuery(m_edit, &m_form->form()));
    if (componentform::failed(answer)) {
      // Not taken: the values the form had, the reason in words.
      const QString message = componentform::failure(answer);
      qInfo().noquote() << QStringLiteral("Placing options refused: %1").arg(message);
      m_edit = before;
      m_form->setForm(m_formAnswer);
      m_form->showRefusal(triedValuesRefused(message));
      continue;
    }
    componentform::takeMoves(m_edit, answer);
    m_formAnswer = answer;
    m_form->setForm(answer);
    m_form->showResult(answer);
    qInfo().noquote() << QStringLiteral("Placing options tried: %1").arg(summary());
    taken = true;
  }
  if (taken) {
    emit changed();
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

void PlacingOptions::placesLater() {
  if (isVisible()) {
    m_placesTimer.start();
  }
}

void PlacingOptions::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  placesLater();
}

} // namespace mitcad
