// SPDX-License-Identifier: MIT
#include "FormPropertiesDialog.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>

#include <QAbstractItemModel>
#include <QAbstractItemView>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonDocument>
#include <QLineEdit>
#include <QListWidget>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/FormulaEditor.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/UiSizes.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/MacParameters.hpp"
#include "FormData.hpp"
#include "ParameterForm.hpp"

namespace mitcad {
namespace {

// The choices of Type and Widget: the JSON value each sends, the first
// one null (Automatic: from what the parameter is).
const char* const kTypes[] = {"", "number", "integer", "boolean", "choice", "text"};
const char* const kWidgets[] = {"", "field", "slider", "checkbox", "dropdown", "pictures"};

int indexOf(const char* const* values, int count, const QString& value) {
  for (int i = 0; i < count; ++i) {
    if (value == QLatin1String(values[i])) {
      return i;
    }
  }
  return 0;
}

// Published's choices: as its group (null), published, not published.
int publishedIndex(const QJsonValue& value) {
  if (value.isBool()) {
    return value.toBool() ? 1 : 2;
  }
  return 0;
}

QJsonValue publishedValue(int index) {
  return index == 1 ? QJsonValue(true) : index == 2 ? QJsonValue(false) : QJsonValue(QJsonValue::Null);
}

// The fields' width at most (mitcad#2691): a wide dialog keeps them near
// their labels.
constexpr int kFieldMost = 400;

// The field column's width at most: a field, the 4 px and the fx button.
// The fx button's width (forms::fxButton), for its room.
int fxWidth() {
  QToolButton probe;
  probe.setAutoRaise(true);
  probe.setToolButtonStyle(Qt::ToolButtonTextOnly);
  probe.setText(QStringLiteral("fx"));
  QFont font = probe.font();
  font.setBold(true);
  font.setItalic(true);
  probe.setFont(font);
  return probe.sizeHint().width();
}

int fieldRowWidth() { return uiRoomSize(kFieldMost) + 4 + fxWidth(); }

// The dialog's form: 8 px at least between a label and its field
// (docs/ui-conventions.md, Spacing; the style's own spacing left "Visible
// when" all but touching its field), the fields growing to their column.
QFormLayout* dialogForm(QDialog* dialog) {
  auto* form = new QFormLayout(dialog);
  form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  form->setHorizontalSpacing(12);
  return form;
}

// A field in the dialog's one field column: the field, then the fx button
// (`fx` not null: it opens the Formula Editor) or the fx button's room, so
// that every field ends at one x; at most kFieldMost wide, and as high as
// the field, so that a taller dialog stretches no row
// (docs/ui-conventions.md, "Alignment").
QWidget* fieldRow(QWidget* field, QToolButton** fx) {
  auto* row = new QWidget;
  auto* layout = new QHBoxLayout(row);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(4);
  layout->addWidget(field, 1);
  QToolButton* button = forms::fxButton(row);
  button->setFocusPolicy(Qt::TabFocus);
  layout->addWidget(button);
  if (fx != nullptr) {
    *fx = button;
  } else {
    // Its room only.
    QSizePolicy policy = button->sizePolicy();
    policy.setRetainSizeWhenHidden(true);
    button->setSizePolicy(policy);
    button->hide();
  }
  row->setMaximumWidth(fieldRowWidth());
  row->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  return row;
}

// Takes the room left under the rows, so that the buttons stay at the
// dialog's bottom and no row stretches.
QWidget* stretchRow() {
  auto* spacer = new QWidget;
  spacer->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
  spacer->setMinimumHeight(0);
  return spacer;
}

// OK and Cancel as every dialog's: the box's standard buttons, text only
// (the application's style gives them no icons, mitcad#5569), named for
// the UI tests.
QDialogButtonBox* okCancelButtons() {
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setObjectName(QStringLiteral("formPropertiesOk"));
  buttons->button(QDialogButtonBox::Cancel)->setObjectName(QStringLiteral("formPropertiesCancel"));
  return buttons;
}

// The type Automatic gives a parameter (as the model's ParamType::derived):
// a text parameter's choice or text, a number without a unit in steps of
// 1 an integer, any other a number.
QString automaticType(const QJsonObject& parameter) {
  const QString unit = parameter.value(QStringLiteral("unit")).toString();
  const QJsonObject limits = parameter.value(QStringLiteral("limits")).toObject();
  if (unit.compare(QStringLiteral("Text"), Qt::CaseInsensitive) == 0) {
    return limits.value(QStringLiteral("values")).toArray().isEmpty() ? QStringLiteral("text")
                                                                       : QStringLiteral("choice");
  }
  const QJsonValue step = limits.value(QStringLiteral("step_number"));
  if (unit.isEmpty() && step.isDouble() && std::abs(step.toDouble() - 1.0) < 1e-12) {
    return QStringLiteral("integer");
  }
  return QStringLiteral("number");
}

QString valueText(const QJsonValue& value) {
  return value.isString() ? value.toString() : forms::numberText(value.toDouble());
}

// A choice's value_labels or value_pictures from the Values table's column.
QJsonObject columnMap(const QTreeWidget* tree, int column) {
  QJsonObject map;
  for (int i = 0; i < tree->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* item = tree->topLevelItem(i);
    const QString text = item->text(column).trimmed();
    if (!text.isEmpty()) {
      map.insert(item->text(0), text);
    }
  }
  return map;
}

QStringList listOrder(const QListWidget* list) {
  QStringList names;
  if (list == nullptr) {
    return names;
  }
  for (int i = 0; i < list->count(); ++i) {
    names << list->item(i)->data(Qt::UserRole).toString();
  }
  return names;
}

QStringList strings(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& item : value.toArray()) {
    out << item.toString();
  }
  return out;
}

} // namespace

FormPropertiesDialog::FormPropertiesDialog(Kind kind, const QJsonObject& item, QWidget* parent)
    : QDialog(parent), m_kind(kind), m_item(item) {
  setObjectName(QStringLiteral("formPropertiesDialog"));
  m_subject = kind == Kind::Parameter ? item.value(QStringLiteral("name")).toString()
                                      : item.value(QStringLiteral("path")).toString();
  setWindowTitle(tr("Form Properties of %1").arg(m_subject));
  if (kind == Kind::Parameter) {
    buildParameter(item);
  } else {
    buildGroup(item);
  }
  qDebug().noquote() << QStringLiteral("Form properties of %1 opened").arg(m_subject);
}

void FormPropertiesDialog::buildParameter(const QJsonObject& parameter) {
  QFormLayout* form = dialogForm(this);
  const QString name = parameter.value(QStringLiteral("name")).toString();
  const QString unit = parameter.value(QStringLiteral("unit")).toString();
  const QStringList typeNames{tr("Number"), tr("Integer"), tr("Boolean"), tr("Choice"), tr("Text")};
  const QStringList widgetNames{tr("Field"), tr("Slider"), tr("Check box"), tr("Drop-down"), tr("Pictures")};

  // In the order the group's dialog has them (mitcad#2691): what the form
  // shows (Label, Help, Widget, Visible when), what the value is (Type,
  // Formula, By formula), then where it is (Published, Per occurrence).
  m_label = new QLineEdit(parameter.value(QStringLiteral("label")).toString());
  m_label->setObjectName(QStringLiteral("formPropertiesLabel"));
  m_label->setPlaceholderText(QString(name).replace(QLatin1Char('_'), QLatin1Char(' ')));
  m_label->setToolTip(tr("The name the form shows"));
  form->addRow(tr("Label"), fieldRow(m_label, nullptr));

  m_help = new QPlainTextEdit(parameter.value(QStringLiteral("help")).toString());
  m_help->setObjectName(QStringLiteral("formPropertiesHelp"));
  m_help->setTabChangesFocus(true);
  m_help->setFixedHeight(m_help->fontMetrics().lineSpacing() * 3 + 12);
  m_help->setToolTip(tr("A sentence or two the form shows as the field's help"));
  form->addRow(tr("Help"), fieldRow(m_help, nullptr));

  // Automatic says what it gives: the control of the parameter's type.
  const QString type = parameter.value(QStringLiteral("type")).toString();
  const QString automatic =
      parameter.contains(QStringLiteral("type_set")) || type.isEmpty() ? automaticType(parameter) : type;
  const int automaticWidget = automatic == QStringLiteral("boolean")  ? 2
                              : automatic == QStringLiteral("choice") ? 3
                                                                      : 0;
  m_widget = new QComboBox;
  m_widget->setObjectName(QStringLiteral("formPropertiesWidget"));
  m_widget->addItem(tr("Automatic (%1)").arg(widgetNames.at(automaticWidget)));
  m_widget->addItems(widgetNames);
  m_widget->setToolTip(tr("The control the form shows; a slider needs a minimum and a maximum"));
  m_widgetAtStart = indexOf(kWidgets, int(std::size(kWidgets)), parameter.value(QStringLiteral("widget")).toString());
  m_widget->setCurrentIndex(m_widgetAtStart);
  form->addRow(tr("Widget"), fieldRow(m_widget, nullptr));

  QToolButton* fx = nullptr;
  m_visibleWhen = new QLineEdit(parameter.value(QStringLiteral("visible_when")).toString());
  m_visibleWhen->setObjectName(QStringLiteral("formPropertiesVisibleWhen"));
  m_visibleWhen->setPlaceholderText(tr("Always shown"));
  m_visibleWhen->setToolTip(tr("A condition: the field is shown only while it is true"));
  form->addRow(tr("Visible when"), fieldRow(m_visibleWhen, &fx));
  fx->setObjectName(QStringLiteral("formPropertiesVisibleWhenFx"));
  fx->setToolTip(tr("Edit the condition in the Formula Editor"));
  connect(fx, &QToolButton::clicked, this, [this] { editFormula(m_visibleWhen, tr("Visible when"), QString(), false); });

  m_type = new QComboBox;
  m_type->setObjectName(QStringLiteral("formPropertiesType"));
  const int automaticIndex = std::max(0, indexOf(kTypes, int(std::size(kTypes)), automatic) - 1);
  m_type->addItem(tr("Automatic (%1)").arg(typeNames.at(automaticIndex)));
  m_type->addItems(typeNames);
  m_type->setToolTip(tr("What the value is; Automatic takes it from the unit and the limits"));
  // Automatic unless the type was set: the model answers `type_set` then.
  const QJsonValue setType = parameter.value(QStringLiteral("type_set"));
  m_typeAtStart = setType.isString() ? indexOf(kTypes, int(std::size(kTypes)), setType.toString()) : 0;
  m_type->setCurrentIndex(m_typeAtStart);
  form->addRow(tr("Type"), fieldRow(m_type, nullptr));

  m_formula = new QLineEdit(parameter.value(QStringLiteral("formula")).toString());
  m_formula->setObjectName(QStringLiteral("formPropertiesFormula"));
  m_formula->setToolTip(tr("The default value as a formula; a value typed on the form overrides it"));
  form->addRow(tr("Formula"), fieldRow(m_formula, &fx));
  fx->setObjectName(QStringLiteral("formPropertiesFormulaFx"));
  fx->setToolTip(tr("Edit the formula in the Formula Editor"));
  connect(fx, &QToolButton::clicked, this, [this, name, unit] { editFormula(m_formula, name, unit, true); });
  m_byFormula = new QCheckBox(tr("By formula"));
  m_byFormula->setObjectName(QStringLiteral("formPropertiesByFormula"));
  const bool hasFormula = !m_formula->text().trimmed().isEmpty();
  m_byFormula->setChecked(hasFormula && !parameter.value(QStringLiteral("overridden")).toBool());
  m_byFormula->setEnabled(hasFormula);
  m_byFormula->setToolTip(tr("The value is the formula's; off keeps the value it has now"));
  form->addRow(QString(), m_byFormula);
  connect(m_formula, &QLineEdit::textChanged, this,
          [this](const QString& text) { m_byFormula->setEnabled(!text.trimmed().isEmpty()); });

  // As its group says what that gives: the group's own choice or its
  // parents' (the owner adds `group_published`), else, without a choice
  // of its own, what the parameter is now.
  bool groupPublished = parameter.value(QStringLiteral("published")).toBool();
  if (parameter.value(QStringLiteral("group_published")).isBool()) {
    groupPublished = parameter.value(QStringLiteral("group_published")).toBool();
  }
  m_published = new QComboBox;
  m_published->setObjectName(QStringLiteral("formPropertiesPublished"));
  m_published->addItems({groupPublished ? tr("As its group (published)") : tr("As its group (not published)"),
                         tr("Published"), tr("Not published")});
  m_published->setToolTip(tr("Whether the parameter is on the design's form"));
  m_publishedAtStart = publishedIndex(parameter.contains(QStringLiteral("published_own"))
                                          ? parameter.value(QStringLiteral("published_own"))
                                          : QJsonValue(QJsonValue::Null));
  m_published->setCurrentIndex(m_publishedAtStart);
  form->addRow(tr("Published"), fieldRow(m_published, nullptr));

  // Where the design is inserted, each occurrence keeps its own value
  // (mitcad#2691: a label's text), not one per component.
  m_perOccurrence = new QCheckBox(tr("Per occurrence"));
  m_perOccurrence->setObjectName(QStringLiteral("formPropertiesPerOccurrence"));
  m_perOccurrence->setChecked(parameter.value(QStringLiteral("per_occurrence")).toBool());
  m_perOccurrence->setToolTip(
      tr("Where the design is inserted, each occurrence keeps its own value, such as a label's text"));
  form->addRow(QString(), m_perOccurrence);

  // A choice's values, each with its label and picture.
  const QJsonArray values = parameter.value(QStringLiteral("limits")).toObject().value(QStringLiteral("values")).toArray();
  if (!values.isEmpty()) {
    m_values = new QTreeWidget;
    m_values->setObjectName(QStringLiteral("formPropertiesValues"));
    panel::setCompactIndentation(m_values, panel::Indent::Flat);
    m_values->setRootIsDecorated(false);
    m_values->setColumnCount(3);
    m_values->setHeaderLabels({tr("Value"), tr("Label"), tr("Picture")});
    m_values->headerItem()->setToolTip(2, tr("An image file beside the design, or the name of an icon of MitCad"));
    m_values->setEditTriggers(QAbstractItemView::DoubleClicked | QAbstractItemView::EditKeyPressed |
                              QAbstractItemView::SelectedClicked);
    m_values->header()->setStretchLastSection(true);
    const QJsonObject labels = parameter.value(QStringLiteral("value_labels")).toObject();
    const QJsonObject pictures = parameter.value(QStringLiteral("value_pictures")).toObject();
    for (const QJsonValue& value : values) {
      const QString expression = valueText(value);
      auto* row = new QTreeWidgetItem(m_values, {expression, labels.value(expression).toString(),
                                                 pictures.value(expression).toString()});
      row->setFlags(row->flags() | Qt::ItemIsEditable);
    }
    m_values->setMinimumHeight((m_values->fontMetrics().lineSpacing() + 8) * (int(values.size()) + 2));
    m_values->setMaximumWidth(uiRoomSize(kFieldMost));
    form->addRow(tr("Values"), m_values);
  } else {
    form->addRow(stretchRow());
  }

  auto* buttons = okCancelButtons();
  form->addRow(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &FormPropertiesDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  mac::styleParameterForm(this, form);
  mac::styleDialogButtons(buttons, nullptr, true);
  m_label->setFocus();
}

void FormPropertiesDialog::buildGroup(const QJsonObject& group) {
  QFormLayout* form = dialogForm(this);
  const QString path = group.value(QStringLiteral("path")).toString();

  // In the parameter's dialog's order: what the form shows, then whether
  // it is published, then the order of what is in it.
  m_label = new QLineEdit(group.value(QStringLiteral("label")).toString());
  m_label->setObjectName(QStringLiteral("formPropertiesLabel"));
  m_label->setPlaceholderText(path.mid(path.lastIndexOf(QLatin1Char('/')) + 1));
  m_label->setToolTip(tr("The section's title on the form"));
  form->addRow(tr("Label"), fieldRow(m_label, nullptr));

  m_help = new QPlainTextEdit(group.value(QStringLiteral("help")).toString());
  m_help->setObjectName(QStringLiteral("formPropertiesHelp"));
  m_help->setTabChangesFocus(true);
  m_help->setFixedHeight(m_help->fontMetrics().lineSpacing() * 3 + 12);
  m_help->setToolTip(tr("A sentence the form shows under the section's title"));
  form->addRow(tr("Help"), fieldRow(m_help, nullptr));

  // An icon of the app's set, or none.
  m_icon = new QComboBox;
  m_icon->setObjectName(QStringLiteral("formPropertiesIcon"));
  m_icon->setIconSize(uiIconSize(16, 16));
  m_icon->addItem(tr("No icon"), QString());
  QStringList icons = QDir(QStringLiteral(":/icons")).entryList({QStringLiteral("*.svg")}, QDir::Files, QDir::Name);
  const QString chosen = group.value(QStringLiteral("icon")).toString();
  for (QString& icon : icons) {
    icon.chop(4); // ".svg"
  }
  if (!chosen.isEmpty() && !icons.contains(chosen)) {
    icons.prepend(chosen);
  }
  for (const QString& icon : std::as_const(icons)) {
    m_icon->addItem(themeIcon(icon), icon, icon);
  }
  m_icon->setCurrentIndex(std::max(0, m_icon->findData(chosen)));
  m_icon->setToolTip(tr("The icon beside the section's title"));
  form->addRow(tr("Icon"), fieldRow(m_icon, nullptr));

  m_collapsed = new QCheckBox(tr("Starts collapsed"));
  m_collapsed->setObjectName(QStringLiteral("formPropertiesCollapsed"));
  m_collapsed->setChecked(group.value(QStringLiteral("collapsed")).toBool());
  form->addRow(QString(), m_collapsed);

  QToolButton* fx = nullptr;
  m_visibleWhen = new QLineEdit(group.value(QStringLiteral("visible_when")).toString());
  m_visibleWhen->setObjectName(QStringLiteral("formPropertiesVisibleWhen"));
  m_visibleWhen->setPlaceholderText(tr("Always shown"));
  m_visibleWhen->setToolTip(tr("A condition: the section is shown only while it is true"));
  form->addRow(tr("Visible when"), fieldRow(m_visibleWhen, &fx));
  fx->setObjectName(QStringLiteral("formPropertiesVisibleWhenFx"));
  fx->setToolTip(tr("Edit the condition in the Formula Editor"));
  connect(fx, &QToolButton::clicked, this, [this] { editFormula(m_visibleWhen, tr("Visible when"), QString(), false); });

  // As its parent group says what that gives (the owner adds
  // `parent_published`: its parents' choice; the top level publishes none).
  const bool parentPublished = group.value(QStringLiteral("parent_published")).toBool();
  m_published = new QComboBox;
  m_published->setObjectName(QStringLiteral("formPropertiesPublished"));
  m_published->addItems({parentPublished ? tr("As its parent group (published)")
                                         : tr("As its parent group (not published)"),
                         tr("Published"), tr("Not published")});
  m_published->setToolTip(tr("Whether the group's parameters are on the design's form; a parameter's own choice wins"));
  m_publishedAtStart = publishedIndex(group.value(QStringLiteral("published")));
  m_published->setCurrentIndex(m_publishedAtStart);
  form->addRow(tr("Published"), fieldRow(m_published, nullptr));

  // The order on the form: dragged in a list, or moved by its Move Up and
  // Move Down beside it, enabled while a row that can move is selected.
  // A row shows the label the form shows, the name in its tooltip.
  const QJsonObject labels = group.value(QStringLiteral("parameter_labels")).toObject();
  const auto orderList = [this, form, &labels](const QString& objectName, const QString& title,
                                               const QStringList& names, const QString& tip) {
    auto* list = new QListWidget;
    list->setObjectName(objectName);
    for (const QString& name : names) {
      const QString shown = labels.value(name).toString();
      auto* item = new QListWidgetItem(shown.isEmpty() ? name : shown, list);
      item->setData(Qt::UserRole, name);
      item->setToolTip(name);
    }
    list->setDragDropMode(QAbstractItemView::InternalMove);
    list->setDefaultDropAction(Qt::MoveAction);
    // As high as its rows, six at most (more scroll).
    list->setFixedHeight((list->fontMetrics().lineSpacing() + 8) * std::min(int(names.size()), 6) +
                         2 * list->frameWidth() + 4);
    list->setToolTip(tip);
    // The list and its buttons in the fields' column, ending where the
    // fields end (the fx button's room after them, as fieldRow keeps it),
    // at the top of their row by the label: the row is as high as the list
    // and the room left goes under the last row only.
    auto* row = new QWidget;
    auto* outer = new QHBoxLayout(row);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(4);
    auto* rowLayout = new QHBoxLayout;
    rowLayout->setContentsMargins(0, 0, 0, 0);
    rowLayout->setSpacing(8);
    outer->addLayout(rowLayout, 1);
    auto* room = new QWidget(row);
    room->setFixedWidth(fxWidth());
    outer->addWidget(room);
    rowLayout->addWidget(list, 1, Qt::AlignTop);
    auto* moves = new QVBoxLayout;
    moves->setContentsMargins(0, 0, 0, 0);
    moves->setSpacing(4);
    auto* up = new QPushButton(tr("Move Up"));
    up->setObjectName(objectName + QStringLiteral("Up"));
    auto* down = new QPushButton(tr("Move Down"));
    down->setObjectName(objectName + QStringLiteral("Down"));
    for (QPushButton* button : {up, down}) {
      // A click leaves the keyboard in the list whose row it moves.
      button->setFocusPolicy(Qt::TabFocus);
      button->setAutoDefault(false);
      button->setEnabled(false);
      moves->addWidget(button);
    }
    moves->addStretch(1);
    rowLayout->addLayout(moves);
    row->setMaximumWidth(fieldRowWidth());
    row->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
    const auto follow = [list, up, down] {
      const int at = list->currentItem() != nullptr && list->currentItem()->isSelected() ? list->currentRow() : -1;
      up->setEnabled(at > 0);
      down->setEnabled(at >= 0 && at < list->count() - 1);
    };
    connect(list, &QListWidget::itemSelectionChanged, row, follow);
    connect(list->model(), &QAbstractItemModel::rowsMoved, row, follow);
    connect(up, &QPushButton::clicked, this, [this, list] { moveInOrder(list, -1); });
    connect(down, &QPushButton::clicked, this, [this, list] { moveInOrder(list, 1); });
    form->addRow(title, row);
    return list;
  };
  m_parametersAtStart = strings(group.value(QStringLiteral("parameters")));
  m_subgroupsAtStart = strings(group.value(QStringLiteral("subgroups")));
  if (m_parametersAtStart.size() > 1) {
    m_parameterOrder = orderList(QStringLiteral("formPropertiesParameterOrder"), tr("Parameters"), m_parametersAtStart,
                                 tr("The group's parameters in their order on the form"));
  }
  if (m_subgroupsAtStart.size() > 1) {
    m_subgroupOrder = orderList(QStringLiteral("formPropertiesSubgroupOrder"), tr("Subgroups"), m_subgroupsAtStart,
                                tr("The group's subgroups in their order on the form"));
  }
  form->addRow(stretchRow());

  auto* buttons = okCancelButtons();
  form->addRow(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &FormPropertiesDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  mac::styleParameterForm(this, form);
  mac::styleDialogButtons(buttons, nullptr, true);
  m_label->setFocus();
}

void FormPropertiesDialog::moveInOrder(QListWidget* list, int by) {
  if (list == nullptr || list->currentRow() < 0) {
    return;
  }
  const int row = list->currentRow();
  const int to = row + by;
  if (to < 0 || to >= list->count()) {
    return;
  }
  QListWidgetItem* item = list->takeItem(row);
  list->insertItem(to, item);
  list->setCurrentRow(to);
  list->setFocus();
}

void FormPropertiesDialog::editFormula(QLineEdit* field, const QString& label, const QString& unit, bool own) {
  const ParameterSource* source = parameterSourceOf(this);
  if (source == nullptr || !source->query) {
    return;
  }
  ParameterFieldOptions options;
  options.label = label;
  // A condition is a truth value; a formula has the parameter's kind and,
  // as Edit Parameters' Edit Formula, its limits.
  options.kind = own ? kindOfUnit(unit) : ParameterKind::Unitless;
  options.anyKind = !own;
  if (own) {
    options.own = m_subject;
  }
  FormulaEditor dialog(*source, options, field->text(), this);
  qDebug().noquote() << QStringLiteral("Formula editor opened for the form properties of %1 (%2) with: %3")
                            .arg(m_subject, label, field->text());
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  field->setText(dialog.expression());
  if (own && dialog.limitsChanged()) {
    m_formulaLimits = dialog.parameterCommand();
  }
}

QJsonArray FormPropertiesDialog::commands() const {
  return m_kind == Kind::Parameter ? parameterCommands() : groupCommands();
}

QJsonArray FormPropertiesDialog::parameterCommands() const {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_parameter")}, {QStringLiteral("name"), m_subject}};
  const auto changed = [&command, this](const char* key, const QString& now) {
    if (now != m_item.value(QLatin1String(key)).toString()) {
      command.insert(QLatin1String(key), now);
    }
  };
  changed("label", m_label->text().trimmed());
  changed("help", m_help->toPlainText().trimmed());
  changed("visible_when", m_visibleWhen->text().trimmed());
  const QString formula = m_formula->text().trimmed();
  changed("formula", formula);
  if (m_type->currentIndex() != m_typeAtStart) {
    const int index = m_type->currentIndex();
    command.insert(QStringLiteral("type"),
                   index == 0 ? QJsonValue(QJsonValue::Null) : QJsonValue(QString::fromLatin1(kTypes[index])));
  }
  if (m_published->currentIndex() != m_publishedAtStart) {
    command.insert(QStringLiteral("published"), publishedValue(m_published->currentIndex()));
  }
  if (m_perOccurrence->isChecked() != m_item.value(QStringLiteral("per_occurrence")).toBool()) {
    command.insert(QStringLiteral("per_occurrence"), m_perOccurrence->isChecked());
  }
  if (m_widget->currentIndex() != m_widgetAtStart) {
    command.insert(QStringLiteral("widget"), QString::fromLatin1(kWidgets[m_widget->currentIndex()]));
  }
  if (m_values != nullptr) {
    const QJsonObject labels = columnMap(m_values, 1);
    if (labels != m_item.value(QStringLiteral("value_labels")).toObject()) {
      command.insert(QStringLiteral("value_labels"), labels.isEmpty() ? QJsonValue(QJsonValue::Null) : labels);
    }
    const QJsonObject pictures = columnMap(m_values, 2);
    if (pictures != m_item.value(QStringLiteral("value_pictures")).toObject()) {
      command.insert(QStringLiteral("value_pictures"), pictures.isEmpty() ? QJsonValue(QJsonValue::Null) : pictures);
    }
  }
  // The formula's limits, as Edit Formula set them.
  for (const char* key : {"min", "max", "step", "strict"}) {
    if (m_formulaLimits.contains(QLatin1String(key))) {
      command.insert(QLatin1String(key), m_formulaLimits.value(QLatin1String(key)));
    }
  }
  // By formula: the formula is the value again (also a changed formula's);
  // off, the value it has now stays as a constant.
  const QString formulaBefore = m_item.value(QStringLiteral("formula")).toString();
  const bool byFormulaBefore = !formulaBefore.isEmpty() && !m_item.value(QStringLiteral("overridden")).toBool();
  if (m_byFormula->isEnabled() && m_byFormula->isChecked() && (!byFormulaBefore || formula != formulaBefore)) {
    command.insert(QStringLiteral("reset"), true);
  } else if (m_byFormula->isEnabled() && !m_byFormula->isChecked() && byFormulaBefore) {
    const QString text = m_item.value(QStringLiteral("text")).toString();
    const bool isText =
        m_item.value(QStringLiteral("unit")).toString().compare(QStringLiteral("Text"), Qt::CaseInsensitive) == 0;
    command.insert(QStringLiteral("expression"), isText ? QStringLiteral("'%1'").arg(text) : text);
  }
  if (command.size() <= 2) {
    return {};
  }
  return QJsonArray{command};
}

QJsonArray FormPropertiesDialog::groupCommands() const {
  QJsonArray commands;
  QJsonObject properties{{QStringLiteral("cmd"), QStringLiteral("set_parameter_group_properties")},
                         {QStringLiteral("group"), m_subject}};
  const auto changed = [&properties, this](const char* key, const QString& now) {
    if (now != m_item.value(QLatin1String(key)).toString()) {
      properties.insert(QLatin1String(key), now);
    }
  };
  changed("label", m_label->text().trimmed());
  changed("help", m_help->toPlainText().trimmed());
  changed("visible_when", m_visibleWhen->text().trimmed());
  changed("icon", m_icon->currentData().toString());
  if (m_collapsed->isChecked() != m_item.value(QStringLiteral("collapsed")).toBool()) {
    properties.insert(QStringLiteral("collapsed"), m_collapsed->isChecked());
  }
  if (m_published->currentIndex() != m_publishedAtStart) {
    properties.insert(QStringLiteral("published"), publishedValue(m_published->currentIndex()));
  }
  if (properties.size() > 2) {
    commands << properties;
  }
  QJsonObject order{{QStringLiteral("cmd"), QStringLiteral("order_parameter_group")},
                    {QStringLiteral("group"), m_subject}};
  if (m_parameterOrder != nullptr && listOrder(m_parameterOrder) != m_parametersAtStart) {
    order.insert(QStringLiteral("parameters"), QJsonArray::fromStringList(listOrder(m_parameterOrder)));
  }
  if (m_subgroupOrder != nullptr && listOrder(m_subgroupOrder) != m_subgroupsAtStart) {
    order.insert(QStringLiteral("subgroups"), QJsonArray::fromStringList(listOrder(m_subgroupOrder)));
  }
  if (order.size() > 2) {
    commands << order;
  }
  return commands;
}

void FormPropertiesDialog::accept() {
  const QJsonArray made = commands();
  qDebug().noquote() << QStringLiteral("Form properties of %1: %2")
                            .arg(m_subject, made.isEmpty() ? QStringLiteral("nothing changed")
                                                           : QString::fromUtf8(QJsonDocument(made).toJson(
                                                                 QJsonDocument::Compact)));
  QDialog::accept();
}

} // namespace mitcad
