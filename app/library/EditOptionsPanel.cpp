// SPDX-License-Identifier: MIT
#include "EditOptionsPanel.hpp"

#include <algorithm>
#include <optional>
#include <utility>

#include <QBoxLayout>
#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QResizeEvent>
#include <QShowEvent>
#include <QVBoxLayout>
#include <QtLogging>

#include "../forms/ParameterForm.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/PanelIcons.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "KeptThreads.hpp"
#include "KeptThreadsNote.hpp"
#include "OptionChooser.hpp"
#include "../framework/InputTurn.hpp"

namespace mitcad {
namespace {

// The scope's choices as the form's leading row (mitcad#2691): side by side
// while they fit, one under the other in a narrow card, the row then as
// high as the choices stacked (its minimum height, which every layout
// honours). It asks no more width than its widest choice, so that the
// row's label keeps its whole width in the form's label column, and takes
// the rest of the row; its minimumSizeHint is one line's, where
// addLeadingRow puts the label.
class ChoicesRow : public QWidget {
public:
  ChoicesRow() {
    m_box = new QBoxLayout(QBoxLayout::LeftToRight, this);
    m_box->setContentsMargins(0, 0, 0, 0);
    m_box->setSpacing(kAcross);
    m_box->setSizeConstraint(QLayout::SetNoConstraint);
  }
  void add(QWidget* choice) {
    m_box->insertWidget(static_cast<int>(m_choices.size()), choice);
    m_choices << choice;
  }
  void finish() { m_box->addStretch(1); }

  QSize sizeHint() const override { return {widest(), m_stacked ? stacked() : lineHeight()}; }
  QSize minimumSizeHint() const override { return {widest(), lineHeight()}; }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    const bool stack = width() < sideBySide();
    if (stack == m_stacked) {
      return;
    }
    m_stacked = stack;
    m_box->setDirection(stack ? QBoxLayout::TopToBottom : QBoxLayout::LeftToRight);
    m_box->setSpacing(stack ? kDown : kAcross);
    // The row as high as the stacked choices: a height that changes with
    // the width is honoured by the form's row layout as a minimum.
    setMinimumHeight(stack ? stacked() : 0);
    updateGeometry();
  }

private:
  static constexpr int kAcross = 12; // between two choices side by side
  static constexpr int kDown = 4;    // between two choices one under the other

  int widest() const {
    int out = 0;
    for (const QWidget* choice : m_choices) {
      out = std::max(out, choice->sizeHint().width());
    }
    return out;
  }
  int sideBySide() const {
    int out = 0;
    for (const QWidget* choice : m_choices) {
      out += choice->sizeHint().width();
    }
    return out + kAcross * std::max<int>(0, static_cast<int>(m_choices.size()) - 1);
  }
  int lineHeight() const {
    int out = 0;
    for (const QWidget* choice : m_choices) {
      out = std::max(out, choice->sizeHint().height());
    }
    return out;
  }
  int stacked() const {
    int out = 0;
    for (const QWidget* choice : m_choices) {
      out += choice->sizeHint().height();
    }
    return out + kDown * std::max<int>(0, static_cast<int>(m_choices.size()) - 1);
  }

  QBoxLayout* m_box = nullptr;
  QList<QWidget*> m_choices;
  bool m_stacked = false;
};

} // namespace

EditOptionsPanel::EditOptionsPanel(JsonRunner query, const QString& component, const QString& name,
                                   const QJsonObject& libraryTable, QWidget* parent)
    : QWidget(parent), m_query(query), m_component(component), m_name(name),
      m_suppliers(libraryTable.value(QStringLiteral("suppliers")).toArray()),
      m_productPage(libraryTable.value(QStringLiteral("supplier_url")).toString()) {
  setObjectName(QStringLiteral("editOptionsPanel"));
  m_box = new QVBoxLayout(this);
  m_box->setContentsMargins(0, 0, 0, 0);
  m_intro = new QLabel(tr("The options of %1, shared by all of its occurrences. Choose a value, or give an "
                          "expression of this design's parameters: the component then follows them.")
                           .arg(name));
  m_intro->setWordWrap(true);
  m_box->addWidget(m_intro);
  // The source design's form when it has one (mitcad#2691); else the
  // choosers of its options.
  m_edit.component = component;
  QJsonObject formAnswer;
  if (m_query) {
    formAnswer = m_query(componentform::formQuery(m_edit));
  }
  const bool withForm = buildForm(formAnswer, libraryTable);
  if (!withForm) {
    m_chooser = new OptionChooser;
    m_chooser->setLogName(QStringLiteral("Edit Options"));
    // The component's own expressions first; then those bound here.
    m_chooser->setOptionsQuery(componentOptionsQuery(std::move(query), component, [this] {
      return m_read ? QJsonValue(m_bound) : QJsonValue();
    }));
    // The library's rows with their standards and suppliers' articles
    // (mitcad#949): the filters above the choosers.
    QStringList standards;
    for (const QJsonValue& value : libraryTable.value(QStringLiteral("standards")).toArray()) {
      standards << value.toString();
    }
    m_chooser->setFilterRows(libraryTable.value(QStringLiteral("rows")).toArray(), standards);
    m_box->addWidget(m_chooser);
  }
  if (withForm) {
    offerThreads(formAnswer);
  } else if (m_query) {
    offerThreads(m_query(
        {{QStringLiteral("query"), QStringLiteral("configure")}, {QStringLiteral("component"), m_component}}));
  }
  // The row's suppliers' articles behind a button that opens their table
  // (mitcad#979).
  m_supplierButton = makeSupplierPartsButton();
  m_box->addWidget(m_supplierButton, 0, Qt::AlignLeft);
  connect(m_supplierButton, &QPushButton::clicked, this, [this] {
    m_supplierRequest.firstSupplier = m_chooser != nullptr ? m_chooser->rowFilter().supplier : QString();
    ::mitcad::showSupplierParts(this, m_supplierRequest);
  });
  QLabel* heading = nullptr;
  if (!withForm) {
    heading = new QLabel(tr("<b>Expressions</b>"));
    m_box->addWidget(heading);
    m_expressionsForm = new QFormLayout;
    m_box->addLayout(m_expressionsForm);
  }
  m_placesTimer.setSingleShot(true);
  m_placesTimer.setInterval(100);
  connect(&m_placesTimer, &QTimer::timeout, this, [this] { logPlaces(); });
  TestSync::watch(&m_placesTimer);

  if (withForm) {
    m_has = true;
    m_read = true;
    showSupplierParts();
    qInfo().noquote() << QStringLiteral("Edit Options form of %1").arg(name);
    return;
  }
  m_has = m_chooser->showOptions() && !m_chooser->answer().options.isEmpty();
  m_read = true;
  for (const PartOption& option : m_chooser->answer().options) {
    if (option.bound) {
      m_bound.insert(option.name, option.parameter);
    }
  }
  if (!m_has && m_modeledThreads != nullptr) {
    // Nothing to choose but its threads (mitcad#6716).
    m_has = true;
    m_intro->setText(tr("%1 has no sizes or options; the choice of its threads is shared by all of its occurrences.")
                         .arg(name));
    heading->hide();
    m_chooser->hide();
    qInfo().noquote() << QStringLiteral("Edit Options of %1: its threads only").arg(name);
  }
  if (!m_has) {
    const QString why = m_chooser->answer().ok() ? tr("it has no options") : m_chooser->answer().error;
    m_intro->setText(tr("%1 cannot be configured here: %2.").arg(name, why));
    qInfo().noquote() << QStringLiteral("Edit Options of %1: no options (%2)").arg(name, logname::text(why));
  }
  fillExpressions();
  showSupplierParts();
  // What OK compares with: the component's own expressions as read.
  m_startParameters = parameters();
  m_startRead = true;
  connect(m_chooser, &OptionChooser::optionsChanged, this, &EditOptionsPanel::fillExpressions);
  connect(m_chooser, &OptionChooser::rowChanged, this, [this] {
    showSupplierParts();
    emit changed();
  });
}

bool EditOptionsPanel::offerThreads(const QJsonObject& answer) {
  const QJsonValue now = answer.value(QStringLiteral("modeled_threads"));
  if (!now.isBool()) {
    return false;
  }
  const bool own = now.toBool();
  m_modeledThreads = new QCheckBox(tr("Modeled threads"));
  m_modeledThreads->setObjectName(QStringLiteral("editOptionsModeledThreads"));
  m_modeledThreads->setToolTip(tr("Cuts the grooves of the threads into the body; off, a thread is shown as rings"));
  m_modeledThreads->setChecked(own);
  m_box->addWidget(m_modeledThreads);
  connect(m_modeledThreads, &QCheckBox::toggled, this, [this, own](bool on) {
    m_edit.modeledThreads = on == own ? std::nullopt : std::optional<bool>(on);
    qInfo().noquote() << QStringLiteral("Edit Options modeled threads: %1")
                             .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    emit changed();
  });
  qInfo().noquote() << QStringLiteral("Edit Options modeled threads: offered, %1")
                           .arg(own ? QStringLiteral("on") : QStringLiteral("off"));
  m_threadsNote = new KeptThreadsNote;
  m_threadsNote->setObjectName(QStringLiteral("editOptionsThreadsKept"));
  m_box->addWidget(m_threadsNote);
  m_ownKept = keptThreadsText(answer);
  m_threadsNote->say(m_ownKept);
  // Back at what the card opened with nothing is previewed.
  connect(this, &EditOptionsPanel::changed, this, [this] { previewed(QJsonObject()); });
  return true;
}

void EditOptionsPanel::previewed(const QJsonObject& answer) {
  if (m_threadsNote == nullptr) {
    return;
  }
  QString kept;
  if (m_modeledThreads->isChecked()) {
    if (!answer.isEmpty()) {
      kept = keptThreadsText(answer);
    } else if (commands().isEmpty()) {
      kept = m_ownKept;
    } else {
      return; // as it was until the size chosen now is previewed
    }
  }
  if (m_threadsNote->say(kept)) {
    qInfo().noquote() << QStringLiteral("Edit Options threads: %1")
                             .arg(kept.isEmpty() ? QStringLiteral("none stays cosmetic") : logname::text(kept));
    placesLater();
  }
}

bool EditOptionsPanel::buildForm(const QJsonObject& answer, const QJsonObject& libraryTable) {
  if (componentform::failed(answer)) {
    qInfo().noquote() << QStringLiteral("Edit Options form not read: %1")
                             .arg(logname::text(componentform::failure(answer)));
  }
  if (answer.isEmpty() || componentform::failed(answer) || forms::readForm(answer).isEmpty()) {
    return false;
  }
  m_libraryRows = libraryTable.value(QStringLiteral("rows")).toArray();
  // The component's own row and expressions: what OK compares with.
  const QJsonObject own =
      m_query({{QStringLiteral("query"), QStringLiteral("configure")}, {QStringLiteral("component"), m_component}});
  m_edit.startConfig = own.value(QStringLiteral("config")).toString();
  for (const PartOption& option : optionsAnswer(own).options) {
    if (!option.parameter.isEmpty()) {
      m_edit.own.insert(option.name, option.parameter);
    }
  }
  m_edit.now = m_edit.own;
  // The form explains itself (docs/ui-conventions.md chapter 19): the
  // scope says whom a change reaches, the fx buttons their tooltips.
  m_intro->hide();
  m_form = new ParameterForm([this](const QJsonObject& command) {
    // Out of the control's own handling: the form is made again.
    m_pending.append(command);
    afterEventWhenReadable(this, [this] { takePending(); });
  });
  m_form->setObjectName(QStringLiteral("editOptionsForm"));
  markPanelIcons(m_form); // its icons at the panel's size (mitcad#7665)
  // A tool card is narrow: the compact form, as the Published Parameters
  // card's (docs/ui-conventions.md, "A parameter form").
  m_form->setCompact(true);
  m_form->setDesignationOnly(true); // mitcad#6920
  // fx on the component's options (not those kept per occurrence, nor
  // those its own design drives).
  m_form->setBindable([this](const forms::Field& field) {
    return field.option && !field.perOccurrence &&
           (!field.driven || componentform::bindings(m_edit).contains(field.name));
  });
  // A binding's field suggests this design's parameters, with the Formula
  // Editor (as the expressions of the choosers did).
  m_form->setBindingEditor([](QLineEdit* edit, const forms::Field& field) {
    ParameterFieldOptions options;
    options.anyKind = true;
    options.create = false;
    options.label = EditOptionsPanel::tr("Option %1").arg(field.name);
    ParameterField::attach(edit, options);
  });
  connect(m_form, &ParameterForm::bindingEdited, this, [this](const QString& option, const QString& expression) {
    m_pending.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("bind")},
                                 {QStringLiteral("name"), option},
                                 {QStringLiteral("expression"), expression}});
    afterEventWhenReadable(this, [this] { takePending(); });
  });
  connect(m_form, &ParameterForm::layoutChanged, this, &EditOptionsPanel::placesLater);
  // The card scrolls as one page (the command panel's own scroll area):
  // the form needs none of its own.
  m_box->addWidget(m_form);
  m_formAnswer = answer;
  showForm(answer);
  m_edit.perOccurrence = componentform::perOccurrenceFields(m_form->form());
  return true;
}

void EditOptionsPanel::showForm(const QJsonObject& answer) {
  // The per-occurrence fields under a heading of their own that names the
  // occurrence they change (mitcad#2691), once it is known.
  const QString heading =
      m_occurrence.isEmpty() ? QString() : componentform::thisOccurrenceText(m_occurrenceName);
  m_form->setForm(componentform::withOccurrenceSection(answer, heading));
  placesLater();
}

void EditOptionsPanel::placesLater() {
  if (isVisible()) {
    m_placesTimer.start();
  }
}

void EditOptionsPanel::takePending() {
  while (!m_pending.isEmpty()) {
    const QJsonObject command = m_pending.takeFirst();
    if (command.value(QStringLiteral("cmd")).toString() == QStringLiteral("bind")) {
      bindingEdited(command.value(QStringLiteral("name")).toString(),
                    command.value(QStringLiteral("expression")).toString());
    } else {
      formCommand(command);
    }
  }
}

void EditOptionsPanel::formCommand(const QJsonObject& command) {
  if (m_form == nullptr) {
    return;
  }
  const componentform::ComponentEdit before = m_edit;
  if (!componentform::take(m_edit, m_form->form(), command)) {
    return;
  }
  refreshForm(before);
}

void EditOptionsPanel::bindingEdited(const QString& option, const QString& expression) {
  if (m_form == nullptr) {
    return;
  }
  const componentform::ComponentEdit before = m_edit;
  componentform::bind(m_edit, option, expression);
  if (componentform::bindings(m_edit).contains(option)) {
    qInfo().noquote() << QStringLiteral("Edit Options bound %1 = %2").arg(option, expression.trimmed());
  } else if (componentform::bindings(before).contains(option)) {
    qInfo().noquote() << QStringLiteral("Edit Options unbound %1").arg(option);
  }
  refreshForm(before);
}

void EditOptionsPanel::refreshForm(const componentform::ComponentEdit& before) {
  const QJsonObject tried = m_query(componentform::formQuery(m_edit));
  QJsonObject answer = tried;
  if (!componentform::failed(tried)) {
    componentform::takeMoves(m_edit, tried);
  }
  // A closed table whose options choose the row: the component starts
  // from the row they chose, with its parameter columns.
  if (!componentform::failed(tried) && componentform::followRow(m_edit, forms::readForm(tried))) {
    qInfo().noquote() << QStringLiteral("Edit Options row followed: %1")
                             .arg(m_edit.config.isEmpty() ? QStringLiteral("its own") : m_edit.config);
    answer = m_query(componentform::formQuery(m_edit));
    if (!componentform::failed(answer)) {
      componentform::takeMoves(m_edit, answer);
    }
  }
  if (componentform::failed(answer)) {
    // Not taken: the values the form had, the reason in words.
    const QString message = componentform::failure(answer);
    qInfo().noquote() << QStringLiteral("Options of %1 refused: %2").arg(m_component, logname::text(message));
    m_edit = before;
    m_form->setBindings(componentform::bindings(m_edit));
    showForm(m_formAnswer);
    m_form->showRefusal(triedValuesRefused(message));
    emit changed();
    return;
  }
  m_formAnswer = answer;
  m_form->setBindings(componentform::bindings(m_edit));
  showForm(answer);
  m_form->showResult(tried);
  m_edit.perOccurrence = componentform::perOccurrenceFields(m_form->form());
  showSupplierParts();
  qInfo().noquote() << QStringLiteral("Edit Options tried: %1").arg(componentform::summary(m_edit));
  emit changed();
}

void EditOptionsPanel::setOccurrence(const QString& occurrence, int occurrences, const QString& shownName) {
  m_occurrence = occurrence;
  m_occurrenceName = shownName;
  m_occurrences = std::max(1, occurrences);
  m_edit.occurrence = occurrence;
  m_edit.occurrences = m_occurrences;
  if (!m_has) {
    return;
  }
  if (m_form != nullptr && !m_edit.perOccurrence.isEmpty() && !occurrence.isEmpty()) {
    // The per-occurrence fields show this occurrence's values.
    m_edit.askOccurrence = true;
    const QJsonObject answer = m_query(componentform::formQuery(m_edit));
    if (!componentform::failed(answer)) {
      m_formAnswer = answer;
    }
    showForm(m_formAnswer);
  }
  if (m_scope != nullptr || m_occurrences < 2 || occurrence.isEmpty()) {
    return;
  }
  // The scope (mitcad#2691): the component, so all of its occurrences, or
  // this occurrence alone, which then gets a component of its own values.
  // With a form, the form's first row: its label in the form's label
  // column, the choices where the controls start (docs/ui-conventions.md
  // chapter 18), one under the other when the card is narrow
  // (ChoicesRow); else a row of its own above the choosers.
  m_scopeInForm = m_form != nullptr;
  ChoicesRow* choices = nullptr;
  QHBoxLayout* row = nullptr;
  if (m_scopeInForm) {
    choices = new ChoicesRow;
    m_scope = choices;
  } else {
    m_scope = new QWidget;
    m_scope->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
    row = new QHBoxLayout(m_scope);
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(12);
    row->addWidget(new QLabel(tr("Apply to")));
  }
  m_scope->setObjectName(QStringLiteral("editOptionsScope"));
  m_all = new QRadioButton(componentform::allOccurrencesText(m_occurrences));
  m_all->setObjectName(QStringLiteral("editOptionsScopeAll"));
  m_all->setToolTip(tr("The component changes, with all of its occurrences"));
  m_all->setChecked(true);
  m_only = new QRadioButton(componentform::onlyThisOccurrenceText(m_occurrenceName));
  m_only->setObjectName(QStringLiteral("editOptionsScopeOnly"));
  m_only->setToolTip(tr("This occurrence gets a component with these values; the others stay as they are"));
  auto* group = new QButtonGroup(m_scope);
  group->addButton(m_all);
  group->addButton(m_only);
  if (choices != nullptr) {
    choices->add(m_all);
    choices->add(m_only);
    choices->finish();
  } else {
    row->addWidget(m_all);
    row->addWidget(m_only);
    row->addStretch(1);
  }
  if (m_scopeInForm) {
    m_form->addLeadingRow(tr("Apply to"), m_scope);
    // Tab: the choices, then the form's controls.
    QWidget::setTabOrder(m_all, m_only);
    if (QWidget* next = m_form->rowChooser(); next != nullptr && next->isVisibleTo(m_form)) {
      QWidget::setTabOrder(m_only, next);
    }
  } else {
    m_box->insertWidget(1, m_scope);
  }
  connect(m_only, &QRadioButton::toggled, this, [this](bool only) {
    m_edit.onlyThis = only;
    qInfo().noquote() << (only ? QStringLiteral("Edit Options scope: only %1").arg(m_occurrence)
                               : QStringLiteral("Edit Options scope: all %1 occurrences").arg(m_occurrences));
    emit changed();
  });
  qInfo().noquote() << QStringLiteral("Edit Options scope: all %1 occurrences").arg(m_occurrences);
}

bool EditOptionsPanel::onlyThisOccurrence() const {
  return m_only != nullptr && m_only->isChecked() && m_occurrences > 1 && !m_occurrence.isEmpty();
}

QJsonArray EditOptionsPanel::commands() const {
  if (!m_has) {
    return {};
  }
  if (m_form != nullptr) {
    return componentform::commands(m_edit);
  }
  // Nothing changed yet: nothing to keep, nothing shown as the card's
  // preview (mitcad#2778).
  const QJsonObject expressions = parameters();
  const bool same = m_startRead && expressions == m_startParameters && config().isEmpty();
  if (same && !onlyThisOccurrence() && !m_edit.modeledThreads) {
    return {};
  }
  // The threads alone changed (mitcad#6716): its options stay its row's.
  QJsonObject command = setComponentParametersCommand(
      m_component, same && m_edit.modeledThreads ? QJsonObject() : expressions);
  if (m_edit.modeledThreads) {
    command.insert(QStringLiteral("modeled_threads"), *m_edit.modeledThreads);
  }
  if (const QString row = config(); !row.isEmpty()) {
    command.insert(QStringLiteral("config"), row);
  }
  if (onlyThisOccurrence()) {
    command.insert(QStringLiteral("occurrence"), m_occurrence);
  }
  return QJsonArray{command};
}

void EditOptionsPanel::fillExpressions() {
  const OptionsAnswer& answer = m_chooser->answer();
  QStringList order;
  for (const PartOption& option : answer.options) {
    order << option.name;
  }
  if (order != m_order) {
    // The old fields go later: one of them may be the sender of this change.
    while (m_expressionsForm->rowCount() > 0) {
      const QFormLayout::TakeRowResult taken = m_expressionsForm->takeRow(0);
      QLayoutItem* const items[] = {taken.labelItem, taken.fieldItem};
      for (QLayoutItem* item : items) {
        if (item == nullptr) {
          continue;
        }
        if (QWidget* widget = item->widget()) {
          widget->hide();
          widget->deleteLater();
        }
        delete item;
      }
    }
    m_expressions.clear();
    m_order = order;
    for (const QString& option : std::as_const(m_order)) {
      auto* edit = new QLineEdit;
      edit->setObjectName(QStringLiteral("optionExpression%1").arg(m_expressions.size()));
      markPanelIcons(edit); // its fx is drawn before it is in the panel (mitcad#7665)
      ParameterFieldOptions fieldOptions;
      fieldOptions.anyKind = true;
      fieldOptions.label = tr("Option %1").arg(option);
      ParameterField::attach(edit, fieldOptions);
      connect(edit, &QLineEdit::editingFinished, this, [this, option] { expressionEdited(option); });
      m_expressionsForm->addRow(option + QLatin1Char(':'), edit);
      m_expressions.insert(option, edit);
    }
  }
  // The choosers above may have been made again: the places anew.
  placesLater();
  for (const PartOption& option : answer.options) {
    QLineEdit* edit = m_expressions.value(option.name);
    if (edit == nullptr || (edit->hasFocus() && edit->isModified())) {
      continue;
    }
    // A value of the source's own formula is not the component's to set.
    const bool sourceDriven = option.driven && !option.bound && !m_bound.contains(option.name);
    edit->setReadOnly(sourceDriven);
    // Another row chosen gives the values (mitcad#2695).
    edit->setEnabled(config().isEmpty());
    QString text;
    if (m_bound.contains(option.name)) {
      text = m_bound.value(option.name).toString();
    } else if (sourceDriven) {
      text = option.expression;
      edit->setToolTip(tr("Set by the component's own formula"));
    } else {
      text = isConstantExpression(option.expression) ? option.expression
                                                     : constantExpression(option, option.valueText);
    }
    edit->setText(text);
    edit->setModified(false);
  }
  emit changed();
}

void EditOptionsPanel::expressionEdited(const QString& option) {
  QLineEdit* edit = m_expressions.value(option);
  const PartOption* shown = m_chooser->answer().option(option);
  if (edit == nullptr || shown == nullptr || edit->isReadOnly()) {
    return;
  }
  const QString text = edit->text().trimmed();
  edit->setModified(false);
  if (text.isEmpty()) {
    fillExpressions();
    return;
  }
  if (isConstantExpression(text)) {
    // A constant: the option is chosen again, no longer bound.
    const bool wasBound = m_bound.contains(option);
    m_bound.remove(option);
    if (wasBound) {
      qInfo().noquote() << QStringLiteral("Edit Options unbound %1").arg(option);
      m_chooser->requery();
    }
    m_chooser->setOption(option, queryValue(*shown, text));
    return;
  }
  if (m_bound.value(option).toString() == text) {
    return;
  }
  m_bound.insert(option, text);
  qInfo().noquote() << QStringLiteral("Edit Options bound %1 = %2").arg(option, text);
  m_chooser->requery();
}

void EditOptionsPanel::showSupplierParts() {
  QJsonObject row;
  QString rowName;
  if (m_chooser != nullptr) {
    rowName = m_chooser->row();
    row = m_chooser->filterRow(rowName);
  } else if (m_form != nullptr) {
    // The row the form's values match, among the library's rows.
    rowName = m_form->form().row;
    for (const QJsonValue& value : std::as_const(m_libraryRows)) {
      if (!rowName.isEmpty() && value.toObject().value(QStringLiteral("name")).toString() == rowName) {
        row = value.toObject();
      }
    }
  }
  const QJsonArray parts = row.value(QStringLiteral("supplier_parts")).toArray();
  const QString numbers = supplierPartsText(parts);
  m_supplierRequest = SupplierPartsRequest();
  m_supplierRequest.row = rowName;
  m_supplierRequest.title = m_name;
  m_supplierRequest.parts = parts;
  m_supplierRequest.suppliers = m_suppliers;
  m_supplierRequest.productPage =
      row.value(QStringLiteral("supplier_url")).toString().isEmpty() ? m_productPage
                                                                       : row.value(QStringLiteral("supplier_url")).toString();
  setSupplierPartsCount(m_supplierButton, parts.size());
  if (!numbers.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit Options supplier part numbers: %1").arg(numbers);
  }
}

QJsonObject EditOptionsPanel::parameters() const {
  if (m_chooser == nullptr) {
    return m_edit.now;
  }
  QJsonObject out;
  const bool otherRow = !config().isEmpty();
  for (const PartOption& option : m_chooser->answer().options) {
    if (m_bound.contains(option.name)) {
      out.insert(option.name, m_bound.value(option.name));
      continue;
    }
    if (option.driven) {
      continue; // the source's own formula
    }
    if (otherRow) {
      // The component's own value removed: the row's holds (mitcad#2695).
      out.insert(option.name, QJsonValue(QJsonValue::Null));
      continue;
    }
    out.insert(option.name, isConstantExpression(option.expression) ? option.expression
                                                                      : constantExpression(option, option.valueText));
  }
  return out;
}

QString EditOptionsPanel::summary() const {
  if (m_form != nullptr) {
    return componentform::summary(m_edit);
  }
  QStringList parts;
  if (const QString row = config(); !row.isEmpty()) {
    parts << QStringLiteral("row %1").arg(row);
  }
  const QJsonObject expressions = parameters();
  for (const QString& option : m_order) {
    if (expressions.value(option).isString()) {
      parts << QStringLiteral("%1 = %2").arg(option, expressions.value(option).toString());
    }
  }
  if (m_edit.modeledThreads) {
    parts << QStringLiteral("modeled threads %1")
                 .arg(*m_edit.modeledThreads ? QStringLiteral("on") : QStringLiteral("off"));
  }
  QString text = parts.join(QStringLiteral(", "));
  if (onlyThisOccurrence()) {
    text += QStringLiteral(" (only %1)").arg(m_occurrence);
  }
  return text;
}

void EditOptionsPanel::offerRows() {
  // A form has its own Row drop-down (mitcad#2691).
  if (m_row != nullptr || !m_has || !m_query || m_chooser == nullptr) {
    return;
  }
  const QJsonObject answer =
      m_query({{QStringLiteral("query"), QStringLiteral("configure")}, {QStringLiteral("component"), m_component}});
  QStringList rows;
  for (const QJsonValue& value : answer.value(QStringLiteral("rows")).toArray()) {
    if (!value.toString().isEmpty()) {
      rows << value.toString();
    }
  }
  if (rows.isEmpty()) {
    return;
  }
  // The component's own row, else the design's default row.
  m_startRow = answer.value(QStringLiteral("config")).toString();
  if (m_startRow.isEmpty()) {
    m_startRow = answer.value(QStringLiteral("default_row")).toString();
  }
  // An open table's rows are presets (docs/ui-conventions.md,
  // Configurations); a closed table's are rows, chosen here also where its
  // options would choose them: the options' choosers here do not set the
  // row the component starts from, whose parameter columns it takes.
  m_presets = !answer.value(QStringLiteral("closed")).toBool();
  m_row = new QComboBox;
  m_row->setObjectName(QStringLiteral("editOptionsRow"));
  m_row->addItems(rows);
  m_row->setCurrentIndex(static_cast<int>(rows.indexOf(m_startRow)));
  m_row->setToolTip(m_presets ? tr("The preset the component's options start from")
                              : tr("The configuration row the design starts from"));
  auto* form = new QFormLayout;
  form->addRow(m_presets ? tr("&Preset:") : tr("&Row:"), m_row);
  m_rowNote = new QLabel;
  m_rowNote->setObjectName(QStringLiteral("editOptionsRowNote"));
  m_rowNote->setWordWrap(true);
  m_rowNote->hide();
  // Under the text, above the choosers, its label in their column.
  m_box->insertLayout(1, form);
  m_box->insertWidget(2, m_rowNote);
  m_chooser->alignLabelsWith(form);
  connect(m_row, &QComboBox::currentIndexChanged, this, [this] { rowChosen(); });
  qInfo().noquote() << QStringLiteral("Edit Options rows: %1 (%2 first)")
                           .arg(rows.join(QStringLiteral(", ")),
                                m_startRow.isEmpty() ? QStringLiteral("none") : m_startRow);
}

QString EditOptionsPanel::config() const {
  if (m_form != nullptr) {
    return m_edit.config;
  }
  if (m_row == nullptr || m_row->currentIndex() < 0 || m_row->currentText() == m_startRow) {
    return {};
  }
  return m_row->currentText();
}

void EditOptionsPanel::rowChosen() {
  const QString row = config();
  const bool own = row.isEmpty();
  // Another row gives the values: the choosers and the expressions wait.
  m_chooser->setEnabled(own);
  for (QLineEdit* edit : std::as_const(m_expressions)) {
    edit->setEnabled(own);
  }
  QString note;
  if (!own && m_presets) {
    note = m_bound.isEmpty()
               ? tr("The options take the values of the preset %1.").arg(row)
               : tr("The options take the values of the preset %1, but for those bound to this design's parameters.")
                     .arg(row);
  } else if (!own) {
    note = m_bound.isEmpty()
               ? tr("The options take the values of row %1.").arg(row)
               : tr("The options take the values of row %1, but for those bound to this design's parameters.")
                     .arg(row);
  }
  m_rowNote->setText(note);
  m_rowNote->setVisible(!note.isEmpty());
  qInfo().noquote() << QStringLiteral("Edit Options row chosen: %1").arg(m_row->currentText());
  placesLater();
  emit changed();
}

bool EditOptionsPanel::takeEdits() {
  const QJsonArray before = commands();
  // A field edited and confirmed with OK at once: taken first.
  for (auto it = m_expressions.cbegin(); it != m_expressions.cend(); ++it) {
    if (it.value()->isModified()) {
      expressionEdited(it.key());
    }
  }
  if (m_form != nullptr) {
    // A field typed in and confirmed with OK at once: its edit (made later,
    // out of the field's own handling) is taken first.
    if (QWidget* focused = focusWidget(); focused != nullptr && m_form->isAncestorOf(focused)) {
      focused->clearFocus();
    }
    takePending();
  }
  return commands() != before;
}

void EditOptionsPanel::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  m_placesTimer.start();
}

void EditOptionsPanel::logPlaces() const {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  const QWidget* host = window();
  if (m_form != nullptr) {
    m_form->logPlaces(host);
  }
  if (m_modeledThreads != nullptr) {
    const QPoint at = host->mapFromGlobal(m_modeledThreads->mapToGlobal(QPoint(8, m_modeledThreads->height() / 2)));
    qDebug().noquote() << QStringLiteral("Edit Options modeled threads at %1,%2").arg(at.x()).arg(at.y());
  }
  for (const QString& option : m_order) {
    const QLineEdit* edit = m_expressions.value(option);
    if (edit == nullptr) {
      continue;
    }
    const QPoint at = host->mapFromGlobal(edit->mapToGlobal(edit->rect().center()));
    qDebug().noquote() << QStringLiteral("Edit Options %1 expression at %2,%3").arg(option).arg(at.x()).arg(at.y());
  }
}

} // namespace mitcad
