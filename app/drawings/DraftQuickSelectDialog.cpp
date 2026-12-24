// SPDX-License-Identifier: MIT
#include "DraftQuickSelectDialog.hpp"

#include <algorithm>
#include <utility>

#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QListWidget>
#include <QPair>
#include <QPushButton>
#include <QRadioButton>
#include <QSignalBlocker>
#include <QVBoxLayout>

namespace mitcad::drawings {
namespace {

const QString kSpace = QStringLiteral("space");
const QString kSelection = QStringLiteral("selection");
const QString kSelectAll = QStringLiteral("select_all");

// An operator as the dialog shows it: its sign before its name, as the
// established dialog has them (the command line takes the signs typed).
QString operatorText(const QString& id, const QString& label) {
  static const QList<QPair<QString, QString>> kSigns = {
      {QStringLiteral("equals"), QStringLiteral("=")},       {QStringLiteral("not_equal"), QStringLiteral("<>")},
      {QStringLiteral("greater_than"), QStringLiteral(">")}, {QStringLiteral("less_than"), QStringLiteral("<")},
      {QStringLiteral("wildcard"), QStringLiteral("*")},
  };
  for (const auto& sign : kSigns) {
    if (sign.first == id) {
      return QStringLiteral("%1 %2").arg(sign.second, label);
    }
  }
  return label;
}

QString compact(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

} // namespace

DraftQuickSelectDialog::DraftQuickSelectDialog(Choices choices, Select select, QWidget* parent)
    : QDialog(parent), m_choices(std::move(choices)), m_select(std::move(select)) {
  setObjectName(QStringLiteral("draftQuickSelectDialog"));
  setWindowTitle(tr("Quick Select"));
  auto* column = new QVBoxLayout(this);
  auto* form = new QFormLayout;
  form->setFieldGrowthPolicy(QFormLayout::ExpandingFieldsGrow);
  column->addLayout(form);

  m_scope = new QComboBox(this);
  m_scope->setObjectName(QStringLiteral("quickSelectScope"));
  m_scope->setToolTip(tr("Whether the whole space shown or only the current selection is searched"));
  form->addRow(tr("Apply to"), m_scope);

  m_type = new QComboBox(this);
  m_type->setObjectName(QStringLiteral("quickSelectType"));
  m_type->setToolTip(tr("The type of entities searched; Multiple searches every type"));
  form->addRow(tr("Object type"), m_type);

  m_properties = new QListWidget(this);
  m_properties->setObjectName(QStringLiteral("quickSelectProperties"));
  m_properties->setToolTip(tr("The property of the type whose value is compared"));
  m_properties->setSelectionMode(QAbstractItemView::SingleSelection);
  m_properties->setMinimumHeight(m_properties->fontMetrics().height() * 8);
  form->addRow(tr("Properties"), m_properties);

  m_operator = new QComboBox(this);
  m_operator->setObjectName(QStringLiteral("quickSelectOperator"));
  m_operator->setToolTip(tr("How the property is compared with the value; Select All takes every entity of the type"));
  form->addRow(tr("Operator"), m_operator);

  // The value: chosen from the drawing's values, or typed (a pattern for
  // Wildcard Match is typed in the list's field too).
  auto* value = new QWidget(this);
  auto* valueRow = new QVBoxLayout(value);
  valueRow->setContentsMargins(0, 0, 0, 0);
  m_valueChoice = new QComboBox(value);
  m_valueChoice->setObjectName(QStringLiteral("quickSelectValueList"));
  m_valueChoice->setEditable(true);
  m_valueChoice->setInsertPolicy(QComboBox::NoInsert);
  m_valueChoice->setToolTip(tr("The value compared with, chosen from the drawing's values or typed"));
  m_valueField = new QLineEdit(value);
  m_valueField->setObjectName(QStringLiteral("quickSelectValue"));
  m_valueField->setToolTip(tr("The value compared with: a length in the drawing's units, a number or a text"));
  valueRow->addWidget(m_valueChoice);
  valueRow->addWidget(m_valueField);
  form->addRow(tr("Value"), value);

  auto* how = new QWidget(this);
  auto* howColumn = new QVBoxLayout(how);
  howColumn->setContentsMargins(0, 0, 0, 0);
  m_include = new QRadioButton(tr("Include in new selection"), how);
  m_include->setObjectName(QStringLiteral("quickSelectInclude"));
  m_include->setToolTip(tr("Selects the entities that meet the condition"));
  m_exclude = new QRadioButton(tr("Exclude from new selection"), how);
  m_exclude->setObjectName(QStringLiteral("quickSelectExclude"));
  m_exclude->setToolTip(tr("Selects the entities of the type that do not meet the condition"));
  m_how = new QButtonGroup(this);
  m_how->addButton(m_include);
  m_how->addButton(m_exclude);
  m_include->setChecked(true);
  howColumn->addWidget(m_include);
  howColumn->addWidget(m_exclude);
  form->addRow(tr("How to apply"), how);

  m_append = new QCheckBox(tr("Append to current selection"), this);
  m_append->setObjectName(QStringLiteral("quickSelectAppend"));
  m_append->setToolTip(tr("Adds what is found to the current selection instead of replacing it"));
  form->addRow(QString(), m_append);

  // A refusal of the model, in words; hidden until there is one.
  m_refusal = new QLabel(this);
  m_refusal->setObjectName(QStringLiteral("quickSelectRefusal"));
  m_refusal->setWordWrap(true);
  m_refusal->hide();
  column->addWidget(m_refusal);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  buttons->setObjectName(QStringLiteral("quickSelectButtons"));
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("quickSelectOk"));
  ok->setToolTip(tr("Selects the entities found and closes the dialog"));
  ok->setDefault(true);
  QPushButton* cancel = buttons->button(QDialogButtonBox::Cancel);
  cancel->setObjectName(QStringLiteral("quickSelectCancel"));
  cancel->setToolTip(tr("Closes the dialog and keeps the selection as it was"));
  column->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &DraftQuickSelectDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &DraftQuickSelectDialog::reject);

  // Each choice asks the model again for what the next ones offer.
  const auto changed = [this] {
    if (!m_filling) {
      refresh();
    }
  };
  connect(m_scope, &QComboBox::currentIndexChanged, this, changed);
  connect(m_type, &QComboBox::currentIndexChanged, this, changed);
  connect(m_properties, &QListWidget::currentRowChanged, this, changed);
  connect(m_operator, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_filling) {
      showValueField();
    }
  });

  // The first answer: Current selection is the default when something is
  // selected, as the command line's default.
  refresh();
  const int selection = m_scope->findData(kSelection);
  if (selection >= 0 && m_scope->currentIndex() != selection) {
    m_scope->setCurrentIndex(selection);
  }
}

QString DraftQuickSelectDialog::chosenType() const {
  return m_type->currentIndex() > 0 ? m_type->currentData().toString() : QString();
}

QString DraftQuickSelectDialog::chosenProperty() const {
  const QListWidgetItem* item = m_properties->currentItem();
  return item != nullptr ? item->data(Qt::UserRole).toString() : QString();
}

QString DraftQuickSelectDialog::chosenOperator() const {
  const QString id = m_operator->currentData().toString();
  return id.isEmpty() ? QStringLiteral("equals") : id;
}

void DraftQuickSelectDialog::refresh() {
  QJsonObject asked{{QStringLiteral("scope"), m_scope->currentIndex() < 0 ? kSpace : m_scope->currentData().toString()}};
  const QString type = chosenType();
  if (!type.isEmpty()) {
    asked.insert(QStringLiteral("type"), type);
  }
  const QString property = chosenProperty();
  if (!property.isEmpty()) {
    asked.insert(QStringLiteral("property"), property);
  }
  const QJsonObject answer = m_choices ? m_choices(asked) : QJsonObject();
  m_filling = true;

  // Apply to: Current selection only with something selected.
  {
    const QString scope = asked.value(QStringLiteral("scope")).toString();
    const QSignalBlocker block(m_scope);
    m_scope->clear();
    m_scope->addItem(tr("Entire drawing"), kSpace);
    if (answer.value(QStringLiteral("selected")).toInt() > 0) {
      m_scope->addItem(tr("Current selection"), kSelection);
    }
    m_scope->setCurrentIndex(std::max(0, m_scope->findData(scope)));
  }
  // Object type: Multiple, then the types there, the chosen one kept.
  const QString shownType = answer.value(QStringLiteral("type")).toString();
  {
    const QSignalBlocker block(m_type);
    m_type->clear();
    m_type->addItem(tr("Multiple"), QString());
    for (const QJsonValue& value : answer.value(QStringLiteral("types")).toArray()) {
      const QJsonObject entry = value.toObject();
      m_type->addItem(entry.value(QStringLiteral("name")).toString(), entry.value(QStringLiteral("type")).toString());
    }
    const int at = shownType.isEmpty() ? 0 : m_type->findData(shownType, Qt::UserRole, Qt::MatchFixedString);
    if (at < 0) {
      // A type the scope no longer holds stays chosen, named as the model
      // asked for it.
      m_type->addItem(shownType, shownType);
      m_type->setCurrentIndex(m_type->count() - 1);
    } else {
      m_type->setCurrentIndex(at);
    }
  }
  // Properties: the type's, the model's choice current.
  const QString shownProperty = answer.value(QStringLiteral("property")).toString();
  const bool propertyChanged = shownProperty != property;
  {
    const QSignalBlocker block(m_properties);
    m_properties->clear();
    for (const QJsonValue& value : answer.value(QStringLiteral("properties")).toArray()) {
      const QJsonObject entry = value.toObject();
      auto* item = new QListWidgetItem(entry.value(QStringLiteral("label")).toString(), m_properties);
      item->setData(Qt::UserRole, entry.value(QStringLiteral("id")).toString());
      if (entry.value(QStringLiteral("id")).toString() == shownProperty) {
        m_properties->setCurrentItem(item);
      }
    }
  }
  // Operators: those that compare the property, the chosen one kept.
  {
    const QString before = m_operator->currentData().toString();
    const QSignalBlocker block(m_operator);
    m_operator->clear();
    for (const QJsonValue& value : answer.value(QStringLiteral("operators")).toArray()) {
      const QJsonObject entry = value.toObject();
      const QString id = entry.value(QStringLiteral("id")).toString();
      m_operator->addItem(operatorText(id, entry.value(QStringLiteral("label")).toString()), id);
    }
    m_operator->setCurrentIndex(std::max(0, m_operator->findData(before)));
  }
  // Values: a list where the property has a set of them, a field
  // otherwise; what was typed kept while the property stays.
  {
    const QString typed = m_valueChoice->isHidden() ? m_valueField->text() : m_valueChoice->currentText();
    const QSignalBlocker block(m_valueChoice);
    m_valueChoice->clear();
    QStringList values;
    for (const QJsonValue& value : answer.value(QStringLiteral("values")).toArray()) {
      values << value.toString();
    }
    m_valueChoice->addItems(values);
    m_valueChoice->setVisible(!values.isEmpty());
    m_valueField->setVisible(values.isEmpty());
    const QString kept = propertyChanged ? QString() : typed;
    if (values.isEmpty()) {
      m_valueField->setText(kept);
    } else {
      const int at = kept.isEmpty() ? 0 : m_valueChoice->findText(kept, Qt::MatchFixedString);
      if (at >= 0) {
        m_valueChoice->setCurrentIndex(at);
      } else {
        m_valueChoice->setEditText(kept);
      }
    }
  }
  m_filling = false;
  showValueField();
  const QString line = QStringLiteral("Quick Select dialog choices: %1, %2, %3 operators, %4 values")
                           .arg(shownType.isEmpty() ? QStringLiteral("Multiple") : shownType, shownProperty)
                           .arg(m_operator->count())
                           .arg(m_valueChoice->count());
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
}

void DraftQuickSelectDialog::showValueField() {
  // Select All compares nothing: no value.
  const bool compared = chosenOperator() != kSelectAll;
  m_valueChoice->setEnabled(compared);
  m_valueField->setEnabled(compared);
}

QJsonObject DraftQuickSelectDialog::filter() const {
  QJsonObject out{{QStringLiteral("scope"), m_scope->currentIndex() < 0 ? kSpace : m_scope->currentData().toString()}};
  const QString type = chosenType();
  if (!type.isEmpty()) {
    out.insert(QStringLiteral("type"), type);
  }
  const QString property = chosenProperty();
  if (!property.isEmpty()) {
    out.insert(QStringLiteral("property"), property);
  }
  const QString op = chosenOperator();
  out.insert(QStringLiteral("operator"), op);
  if (op != kSelectAll) {
    out.insert(QStringLiteral("value"),
               (m_valueChoice->isHidden() ? m_valueField->text() : m_valueChoice->currentText()).trimmed());
  }
  out.insert(QStringLiteral("apply"), m_exclude->isChecked() ? QStringLiteral("exclude") : QStringLiteral("include"));
  if (m_append->isChecked()) {
    out.insert(QStringLiteral("append"), true);
  }
  return out;
}

void DraftQuickSelectDialog::accept() {
  const QJsonObject chosen = filter();
  qDebug().noquote() << QStringLiteral("Quick Select dialog filter: %1").arg(compact(chosen));
  const QString why = m_select ? m_select(chosen) : QString();
  if (!why.isEmpty()) {
    m_refusal->setText(why);
    m_refusal->show();
    return;
  }
  m_refusal->hide();
  QDialog::accept();
}

} // namespace mitcad::drawings
