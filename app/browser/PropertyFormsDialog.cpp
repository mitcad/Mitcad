// SPDX-License-Identifier: MIT
#include "PropertyFormsDialog.hpp"

#include <algorithm>
#include <exception>

#include <QAbstractItemView>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSaveFile>
#include <QSet>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>
#include <QVariant>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* field) {
  return object.value(QLatin1String(field)).toString();
}

// The editors a field can have: the model's name and the shown one; the
// types Add Property offers, in its order, with Choice (mitcad#5675). The
// design's own types follow them in the list.
struct EditorKind {
  const char* id;
  const char* label;
};

constexpr EditorKind kEditors[] = {
    {"text", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Text")},
    {"integer", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Integer")},
    {"number", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Number")},
    {"length", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Length")},
    {"area", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Area")},
    {"volume", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Volume")},
    {"mass", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Mass")},
    {"angle", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Angle")},
    {"yes_no", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Yes/No")},
    {"date", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Date")},
    {"choice", QT_TRANSLATE_NOOP("mitcad::PropertyFormEditor", "Choice")},
};

// An own type's field (mitcad#5675): the model's editor, and the prefix of
// its item's data in the Editor list before the type's name.
const QString kOwnTypeEditor = QStringLiteral("own_type");
const QString kOwnTypePrefix = QStringLiteral("own_type:");

// Whether an editor reads a quantity: a number in the type's unit, a value
// with its unit or one parameter (mitcad#5675).
bool quantityEditor(const QString& editor) {
  static const QStringList quantities{QStringLiteral("length"), QStringLiteral("area"), QStringLiteral("volume"),
                                      QStringLiteral("mass"), QStringLiteral("angle")};
  return quantities.contains(editor);
}

// The columns of the form editor's table of fields.
enum FieldColumn { kSet, kKey, kLabel, kEditor, kChoices, kDefault, kRequired, kColumns };

// A field as the editor's table holds it.
struct FieldRow {
  QString set;
  QString key;
  QString label;
  QString editor = QStringLiteral("text");
  QString ownType; // an own type's field's type (mitcad#5675)
  QString choices; // separated by commas
  QString defaultText;
  bool required = false;
};

// A field's default as text: yes or no, a number, a text.
QString defaultText(const QJsonValue& value) {
  if (value.isBool()) {
    return value.toBool() ? QStringLiteral("yes") : QStringLiteral("no");
  }
  if (value.isDouble()) {
    return QString::number(value.toDouble(), 'g', 12);
  }
  return value.toString();
}

// The editor a property set and key is best edited with, from the
// property as Property Sets gives it: yes/no, its type's choices, its own
// type, else its standard type's editor (mitcad#5675), else text.
FieldRow rowOfProperty(const QJsonObject& property) {
  FieldRow row;
  row.set = text(property, "set");
  row.key = text(property, "key");
  const QString base = text(property, "base");
  const QString type = text(property, "type");
  const QJsonArray choices = property.value(QStringLiteral("choices")).toArray();
  if (base == QStringLiteral("boolean")) {
    row.editor = QStringLiteral("yes_no");
  } else if (!choices.isEmpty()) {
    row.editor = QStringLiteral("choice");
    QStringList names;
    for (const QJsonValue& choice : choices) {
      names << choice.toString();
    }
    row.choices = names.join(QStringLiteral(", "));
  } else if (!type.isEmpty() && type != base) {
    row.editor = kOwnTypeEditor;
    row.ownType = type;
  } else if (base == QStringLiteral("integer") || base == QStringLiteral("number") ||
             base == QStringLiteral("date") || quantityEditor(base)) {
    row.editor = base;
  }
  return row;
}

// A field's item data in the Editor list: the editor, an own type's field
// its type after kOwnTypePrefix.
QString editorData(const FieldRow& row) {
  return row.editor == kOwnTypeEditor ? kOwnTypePrefix + row.ownType : row.editor;
}

// New Property Form and Edit Property Form: the form's name and its fields
// in order (Set, Key, Label, Editor, Choices, Default, Required), each one
// added empty or from a property the levels have; Save keeps it with
// `save_property_form` and stays open with the model's reason when the
// model refuses it.
class PropertyFormEditor : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PropertyFormEditor)

public:
  PropertyFormEditor(DocumentHost& host, const QJsonObject& form, const QJsonArray& levels, QWidget* parent)
      : QDialog(parent), m_host(host), m_original(text(form, "name")) {
    setWindowTitle(m_original.isEmpty() ? tr("New Property Form") : tr("Edit Property Form"));
    resize(820, 420);
    auto* layout = new QVBoxLayout(this);
    auto* top = new QFormLayout;
    m_name = new QLineEdit(m_original);
    m_name->setObjectName(QStringLiteral("propertyFormName"));
    top->addRow(tr("Name"), m_name);
    // The properties the levels have, to bind a field to.
    m_property = new QComboBox;
    m_property->setObjectName(QStringLiteral("propertyFormProperty"));
    m_property->addItem(tr("New property"), QJsonObject());
    QSet<QString> listed;
    for (const QJsonValue& level : levels) {
      for (const QJsonValue& set : level.toObject().value(QStringLiteral("sets")).toArray()) {
        for (const QJsonValue& value : set.toObject().value(QStringLiteral("properties")).toArray()) {
          const QJsonObject property = value.toObject();
          if (property.value(QStringLiteral("read_only")).toBool()) {
            continue;
          }
          const QString name = QStringLiteral("%1 / %2").arg(text(property, "set"), text(property, "key"));
          if (listed.contains(name.toLower())) {
            continue;
          }
          listed.insert(name.toLower());
          m_property->addItem(name, property);
        }
      }
    }
    m_property->setToolTip(tr("The property a new field writes: one the levels have, or a new one"));
    top->addRow(tr("Property"), m_property);
    layout->addLayout(top);
    // The design's own types, after the standard ones in the Editor list
    // as Add… lists them (mitcad#5675).
    try {
      const QJsonObject answer =
          m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_types")}});
      for (const QJsonValue& value : answer.value(QStringLiteral("types")).toArray()) {
        m_ownTypes << text(value.toObject(), "name");
      }
    } catch (const std::exception&) {
      // The standard types only.
    }

    m_table = new QTableWidget(0, kColumns);
    m_table->setObjectName(QStringLiteral("propertyFormFields"));
    m_table->setHorizontalHeaderLabels(
        {tr("Set"), tr("Key"), tr("Label"), tr("Editor"), tr("Choices"), tr("Default"), tr("Required")});
    m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
    m_table->setSelectionMode(QAbstractItemView::SingleSelection);
    m_table->horizontalHeader()->setSectionResizeMode(kChoices, QHeaderView::Stretch);
    m_table->verticalHeader()->setVisible(false);
    layout->addWidget(m_table, 1);
    auto* hint = new QLabel(tr("Choices are separated by commas. A yes/no default is yes or no; a length or "
                               "another quantity may have its unit, a date is YYYY-MM-DD."));
    hint->setWordWrap(true);
    layout->addWidget(hint);

    auto* rows = new QHBoxLayout;
    auto* add = new QPushButton(tr("Add Field"));
    add->setToolTip(tr("Add a field for the property chosen above"));
    m_removeField = new QPushButton(tr("Remove Field"));
    m_up = new QPushButton(tr("Move Up"));
    m_down = new QPushButton(tr("Move Down"));
    for (QPushButton* button : {add, m_removeField, m_up, m_down}) {
      button->setAutoDefault(false);
      rows->addWidget(button);
    }
    rows->addStretch(1);
    layout->addLayout(rows);

    m_error = new QLabel;
    m_error->setWordWrap(true);
    setErrorStyleSheet(m_error);
    layout->addWidget(m_error);
    auto* buttons = new QDialogButtonBox;
    auto* save = buttons->addButton(tr("Save"), QDialogButtonBox::AcceptRole);
    buttons->addButton(QDialogButtonBox::Cancel);
    layout->addWidget(buttons);
    mac::styleDialogButtons(buttons, save);
    mac::styleDialog(this);

    connect(add, &QPushButton::clicked, this, &PropertyFormEditor::addField);
    connect(m_removeField, &QPushButton::clicked, this, &PropertyFormEditor::removeField);
    connect(m_up, &QPushButton::clicked, this, [this] { moveField(-1); });
    connect(m_down, &QPushButton::clicked, this, [this] { moveField(1); });
    connect(buttons, &QDialogButtonBox::accepted, this, &PropertyFormEditor::save);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(m_table, &QTableWidget::itemSelectionChanged, this, &PropertyFormEditor::updateButtons);

    QList<FieldRow> fields;
    for (const QJsonValue& value : form.value(QStringLiteral("fields")).toArray()) {
      const QJsonObject field = value.toObject();
      FieldRow row;
      row.set = text(field, "set");
      row.key = text(field, "key");
      row.label = text(field, "label");
      row.editor = text(field, "editor");
      row.ownType = text(field, "own_type");
      QStringList choices;
      for (const QJsonValue& choice : field.value(QStringLiteral("choices")).toArray()) {
        choices << choice.toString();
      }
      row.choices = choices.join(QStringLiteral(", "));
      row.defaultText = defaultText(field.value(QStringLiteral("default")));
      row.required = field.value(QStringLiteral("required")).toBool();
      fields << row;
    }
    writeRows(fields);
    updateButtons();
    m_name->setFocus();
  }

  // The name the form was saved under.
  QString savedName() const { return m_saved; }

private:
  QString cell(int row, int column) const {
    const QTableWidgetItem* item = m_table->item(row, column);
    return item != nullptr ? item->text().trimmed() : QString();
  }

  QList<FieldRow> readRows() const {
    QList<FieldRow> rows;
    for (int r = 0; r < m_table->rowCount(); ++r) {
      FieldRow row;
      row.set = cell(r, kSet);
      row.key = cell(r, kKey);
      row.label = cell(r, kLabel);
      if (const auto* editor = qobject_cast<QComboBox*>(m_table->cellWidget(r, kEditor))) {
        const QString chosenEditor = editor->currentData().toString();
        if (chosenEditor.startsWith(kOwnTypePrefix)) {
          row.editor = kOwnTypeEditor;
          row.ownType = chosenEditor.mid(kOwnTypePrefix.size());
        } else {
          row.editor = chosenEditor;
        }
      }
      row.choices = cell(r, kChoices);
      row.defaultText = cell(r, kDefault);
      const QTableWidgetItem* required = m_table->item(r, kRequired);
      row.required = required != nullptr && required->checkState() == Qt::Checked;
      rows << row;
    }
    return rows;
  }

  void writeRows(const QList<FieldRow>& rows) {
    m_table->setRowCount(0);
    m_table->setRowCount(static_cast<int>(rows.size()));
    for (int r = 0; r < m_table->rowCount(); ++r) {
      const FieldRow& row = rows.at(r);
      m_table->setItem(r, kSet, new QTableWidgetItem(row.set));
      m_table->setItem(r, kKey, new QTableWidgetItem(row.key));
      m_table->setItem(r, kLabel, new QTableWidgetItem(row.label));
      auto* editor = new QComboBox;
      for (const EditorKind& kind : kEditors) {
        editor->addItem(tr(kind.label), QString::fromLatin1(kind.id));
      }
      // The design's own types by their names (mitcad#5675); a field's
      // type the design does not have stays listed, so that it is kept.
      QStringList own = m_ownTypes;
      if (row.editor == kOwnTypeEditor && !row.ownType.isEmpty() && !own.contains(row.ownType, Qt::CaseInsensitive)) {
        own << row.ownType;
      }
      for (const QString& type : own) {
        editor->addItem(type, kOwnTypePrefix + type);
      }
      editor->setCurrentIndex(std::max(0, editor->findData(editorData(row), Qt::UserRole, Qt::MatchFixedString)));
      m_table->setCellWidget(r, kEditor, editor);
      m_table->setItem(r, kChoices, new QTableWidgetItem(row.choices));
      m_table->setItem(r, kDefault, new QTableWidgetItem(row.defaultText));
      auto* required = new QTableWidgetItem;
      required->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
      required->setCheckState(row.required ? Qt::Checked : Qt::Unchecked);
      m_table->setItem(r, kRequired, required);
    }
  }

  void addField() {
    QList<FieldRow> rows = readRows();
    const QJsonObject property = m_property->currentData().toJsonObject();
    FieldRow row = property.isEmpty() ? FieldRow() : rowOfProperty(property);
    if (row.set.isEmpty()) {
      row.set = rows.isEmpty() ? QStringLiteral("Properties") : rows.last().set;
    }
    rows << row;
    writeRows(rows);
    m_table->selectRow(static_cast<int>(rows.size()) - 1);
    if (row.key.isEmpty()) {
      m_table->editItem(m_table->item(static_cast<int>(rows.size()) - 1, kKey));
    }
    qDebug().noquote() << QStringLiteral("Property form field added: %1/%2").arg(row.set, row.key);
  }

  void removeField() {
    const int at = m_table->currentRow();
    if (at < 0) {
      return;
    }
    QList<FieldRow> rows = readRows();
    rows.removeAt(at);
    writeRows(rows);
    if (!rows.isEmpty()) {
      m_table->selectRow(std::min(at, static_cast<int>(rows.size()) - 1));
    }
    updateButtons();
  }

  void moveField(int step) {
    const int at = m_table->currentRow();
    const int to = at + step;
    if (at < 0 || to < 0 || to >= m_table->rowCount()) {
      return;
    }
    QList<FieldRow> rows = readRows();
    rows.swapItemsAt(at, to);
    writeRows(rows);
    m_table->selectRow(to);
  }

  void updateButtons() {
    const int at = m_table->currentRow();
    m_removeField->setEnabled(at >= 0);
    m_up->setEnabled(at > 0);
    m_down->setEnabled(at >= 0 && at + 1 < m_table->rowCount());
  }

  void save() {
    const QString name = m_name->text().trimmed();
    QJsonArray fields;
    for (const FieldRow& row : readRows()) {
      QJsonObject field{{QStringLiteral("set"), row.set},
                        {QStringLiteral("key"), row.key},
                        {QStringLiteral("editor"), row.editor}};
      if (!row.label.isEmpty()) {
        field.insert(QStringLiteral("label"), row.label);
      }
      if (row.editor == kOwnTypeEditor) {
        field.insert(QStringLiteral("own_type"), row.ownType);
      }
      if (row.editor == QStringLiteral("choice")) {
        QJsonArray choices;
        for (const QString& choice : row.choices.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
          if (!choice.trimmed().isEmpty()) {
            choices.append(choice.trimmed());
          }
        }
        field.insert(QStringLiteral("choices"), choices);
      }
      if (!row.defaultText.isEmpty()) {
        field.insert(QStringLiteral("default"), row.defaultText);
      }
      if (row.required) {
        field.insert(QStringLiteral("required"), true);
      }
      fields.append(field);
    }
    if (m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("save_property_form")},
                                {QStringLiteral("name"), name},
                                {QStringLiteral("fields"), fields}})) {
      qDebug().noquote() << QStringLiteral("Property form saved: %1 (%2 fields)").arg(name).arg(fields.size());
      m_saved = name;
      accept();
      return;
    }
    m_error->setText(modelMessage(m_host.lastError()));
    qDebug().noquote() << QStringLiteral("Property form %1 refused: %2").arg(name, logname::text(m_host.lastError()));
  }

  DocumentHost& m_host;
  QString m_original;
  QString m_saved;
  QLineEdit* m_name;
  QComboBox* m_property;
  QStringList m_ownTypes; // the design's own types (mitcad#5675)
  QTableWidget* m_table;
  QPushButton* m_removeField;
  QPushButton* m_up;
  QPushButton* m_down;
  QLabel* m_error;
};

} // namespace

PropertyFormsDialog::PropertyFormsDialog(DocumentHost& host, const QJsonArray& levels, QWidget* parent)
    : QDialog(parent), m_host(host), m_levels(levels) {
  setWindowTitle(tr("Property Forms"));
  resize(560, 480);
  auto* layout = new QVBoxLayout(this);

  auto* top = new QFormLayout;
  auto* chooser = new QHBoxLayout;
  m_form = new QComboBox;
  m_form->setObjectName(QStringLiteral("propertyFormChooser"));
  m_form->setToolTip(tr("The form to fill in"));
  m_new = new QPushButton(tr("New…"));
  m_new->setToolTip(tr("Define a new form: its fields, their editors, defaults and required fields"));
  m_edit = new QPushButton(tr("Edit…"));
  m_edit->setToolTip(tr("Change the chosen form's fields"));
  m_remove = new QPushButton(tr("Remove"));
  m_remove->setToolTip(tr("Remove the chosen form; the values it filled in stay"));
  chooser->addWidget(m_form, 1);
  for (QPushButton* button : {m_new, m_edit, m_remove}) {
    button->setAutoDefault(false);
    chooser->addWidget(button);
  }
  top->addRow(tr("Form"), chooser);
  m_owner = new QComboBox;
  m_owner->setObjectName(QStringLiteral("propertyFormOwner"));
  m_owner->setToolTip(tr("Where the values are set: the component, the occurrence or the body"));
  for (const QJsonValue& value : levels) {
    const QJsonObject level = value.toObject();
    const QString kind = text(level, "level");
    const QString shown = kind == QStringLiteral("component")    ? tr("Component %1")
                          : kind == QStringLiteral("occurrence") ? tr("Occurrence %1")
                                                                 : tr("Body %1");
    m_owner->addItem(shown.arg(text(level, "name")), text(level, "owner"));
  }
  top->addRow(tr("Apply to"), m_owner);
  layout->addLayout(top);

  m_fieldsBox = new QWidget;
  m_fieldsBox->setObjectName(QStringLiteral("propertyFormFields"));
  m_fields = new QFormLayout(m_fieldsBox);
  layout->addWidget(m_fieldsBox);
  m_empty = new QLabel(tr("The design has no property forms yet. New… defines one, Import… reads one from a file."));
  m_empty->setWordWrap(true);
  layout->addWidget(m_empty);
  layout->addStretch(1);

  m_message = new QLabel;
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  layout->addWidget(m_message);

  auto* buttons = new QDialogButtonBox;
  m_import = new QPushButton(tr("Import…"));
  m_import->setToolTip(tr("Read forms from a forms file, such as one exported from another design"));
  m_export = new QPushButton(tr("Export…"));
  m_export->setToolTip(tr("Write the design's forms to a file that other designs import"));
  m_apply = new QPushButton(tr("Apply"));
  m_apply->setToolTip(tr("Check every field and set the values together, as one undo step"));
  m_cancel = new QPushButton(tr("Cancel"));
  for (QPushButton* button : {m_import, m_export, m_apply, m_cancel}) {
    button->setAutoDefault(false);
  }
  buttons->addButton(m_import, QDialogButtonBox::ResetRole);
  buttons->addButton(m_export, QDialogButtonBox::ResetRole);
  buttons->addButton(m_apply, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_cancel, QDialogButtonBox::RejectRole);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons, m_apply);
  mac::styleDialog(this);

  connect(m_new, &QPushButton::clicked, this, &PropertyFormsDialog::newForm);
  connect(m_edit, &QPushButton::clicked, this, &PropertyFormsDialog::editForm);
  connect(m_remove, &QPushButton::clicked, this, &PropertyFormsDialog::removeForm);
  connect(m_import, &QPushButton::clicked, this, &PropertyFormsDialog::importForms);
  connect(m_export, &QPushButton::clicked, this, &PropertyFormsDialog::exportForms);
  connect(m_apply, &QPushButton::clicked, this, &PropertyFormsDialog::apply);
  connect(m_cancel, &QPushButton::clicked, this, &QDialog::reject);
  connect(m_form, qOverload<int>(&QComboBox::currentIndexChanged), this, [this] {
    if (!m_loading) {
      fill();
    }
  });
  connect(m_owner, qOverload<int>(&QComboBox::currentIndexChanged), this, [this] {
    if (!m_loading) {
      fill();
    }
  });
  loadForms(QString());
}

QString PropertyFormsDialog::currentForm() const { return m_form->currentText(); }

void PropertyFormsDialog::loadForms(const QString& select) {
  const QString chosen = select.isEmpty() ? currentForm() : select;
  m_loading = true;
  m_form->clear();
  try {
    const QJsonObject answer = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_forms")}});
    for (const QJsonValue& value : answer.value(QStringLiteral("forms")).toArray()) {
      m_form->addItem(text(value.toObject(), "name"));
    }
  } catch (const std::exception& e) {
    m_message->setText(modelMessage(e.what()));
  }
  m_form->setCurrentIndex(std::max(0, m_form->findText(chosen)));
  m_loading = false;
  qDebug().noquote() << QStringLiteral("Property forms listed: %1, chosen %2").arg(m_form->count()).arg(currentForm());
  fill();
}

void PropertyFormsDialog::fill() {
  m_rows.clear();
  while (m_fields->rowCount() > 0) {
    m_fields->removeRow(0);
  }
  m_message->clear();
  const QString name = currentForm();
  const QString owner = m_owner->currentData().toString();
  m_empty->setVisible(m_form->count() == 0);
  updateButtons();
  if (name.isEmpty() || owner.isEmpty()) {
    return;
  }
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_form")},
                                         {QStringLiteral("name"), name},
                                         {QStringLiteral("owner"), owner}});
  } catch (const std::exception& e) {
    m_message->setText(modelMessage(e.what()));
    return;
  }
  QStringList logged;
  for (const QJsonValue& value : answer.value(QStringLiteral("fields")).toArray()) {
    const QJsonObject field = value.toObject();
    Row row;
    row.editor = text(field, "editor");
    row.label = text(field, "label");
    const QJsonValue current = field.value(QStringLiteral("value"));
    // An own type's field (mitcad#5675) as its type is edited: yes or no,
    // one of the values it allows, else typed.
    const bool ownType = row.editor == kOwnTypeEditor;
    const bool yesNo =
        row.editor == QStringLiteral("yes_no") || (ownType && text(field, "base") == QStringLiteral("boolean"));
    const QJsonArray choices =
        field.value(ownType ? QStringLiteral("values") : QStringLiteral("choices")).toArray();
    if (yesNo || row.editor == QStringLiteral("choice") || (ownType && !choices.isEmpty())) {
      auto* combo = new QComboBox;
      // Empty: no value (a required field then cannot be applied).
      combo->addItem(QString(), QVariant());
      if (yesNo) {
        combo->addItem(tr("Yes"), true);
        combo->addItem(tr("No"), false);
        combo->setCurrentIndex(current.isBool() ? (current.toBool() ? 1 : 2) : 0);
      } else {
        for (const QJsonValue& choice : choices) {
          combo->addItem(choice.toString(), choice.toString());
        }
        // A stored value that is none of the choices shows as it is; Apply
        // then names the field.
        if (current.isString() && combo->findData(current.toString()) < 0) {
          combo->addItem(current.toString(), current.toString());
        }
        combo->setCurrentIndex(current.isString() ? std::max(0, combo->findData(current.toString())) : 0);
      }
      row.widget = combo;
    } else {
      auto* edit = new QLineEdit(current.isString() ? current.toString() : QString());
      if (row.editor == QStringLiteral("number")) {
        edit->setPlaceholderText(tr("A number"));
      } else if (row.editor == QStringLiteral("integer")) {
        edit->setPlaceholderText(tr("A whole number"));
      } else if (quantityEditor(row.editor)) {
        edit->setPlaceholderText(tr("A number, a value with its unit or {param:Name}"));
      } else if (row.editor == QStringLiteral("date")) {
        edit->setPlaceholderText(tr("YYYY-MM-DD"));
      }
      row.widget = edit;
    }
    row.widget->setObjectName(QStringLiteral("propertyFormField%1").arg(m_rows.size()));
    row.widget->setToolTip(QStringLiteral("%1 / %2").arg(text(field, "set"), text(field, "key")));
    row.problem = new QLabel;
    row.problem->setWordWrap(true);
    setErrorStyleSheet(row.problem);
    row.problem->hide();
    auto* cell = new QWidget;
    auto* stack = new QVBoxLayout(cell);
    stack->setContentsMargins(0, 0, 0, 0);
    stack->addWidget(row.widget);
    stack->addWidget(row.problem);
    const bool required = field.value(QStringLiteral("required")).toBool();
    m_fields->addRow(required ? tr("%1 (required)").arg(row.label) : row.label, cell);
    logged << QStringLiteral("%1=%2 (%3)").arg(row.label, current.isBool() ? (current.toBool() ? QStringLiteral("yes") : QStringLiteral("no")) : current.toString(), text(field, "from"));
    m_rows << row;
  }
  qDebug().noquote() << QStringLiteral("Property form %1 on %2: %3").arg(name, owner, logged.join(QStringLiteral(", ")));
}

QJsonArray PropertyFormsDialog::values() const {
  QJsonArray values;
  for (const Row& row : m_rows) {
    if (const auto* combo = qobject_cast<const QComboBox*>(row.widget)) {
      values.append(QJsonValue::fromVariant(combo->currentData()));
    } else if (const auto* edit = qobject_cast<const QLineEdit*>(row.widget)) {
      values.append(edit->text());
    } else {
      values.append(QJsonValue());
    }
  }
  return values;
}

bool PropertyFormsDialog::showProblems(const QJsonArray& problems) {
  for (Row& row : m_rows) {
    row.problem->clear();
    row.problem->hide();
  }
  for (const QJsonValue& value : problems) {
    const QJsonObject problem = value.toObject();
    const int at = problem.value(QStringLiteral("field")).toInt(-1);
    if (at >= 0 && at < m_rows.size()) {
      Row& row = m_rows[at];
      row.problem->setText(modelMessage(text(problem, "message")));
      row.problem->show();
    }
  }
  return !problems.isEmpty();
}

void PropertyFormsDialog::apply() {
  const QString name = currentForm();
  const QString owner = m_owner->currentData().toString();
  if (name.isEmpty() || owner.isEmpty()) {
    return;
  }
  const QJsonArray given = values();
  QJsonArray problems;
  try {
    problems = m_host.model()
                   .queryObject({{QStringLiteral("query"), QStringLiteral("property_form")},
                                 {QStringLiteral("name"), name},
                                 {QStringLiteral("owner"), owner},
                                 {QStringLiteral("values"), given}})
                   .value(QStringLiteral("problems"))
                   .toArray();
  } catch (const std::exception& e) {
    m_message->setText(modelMessage(e.what()));
    return;
  }
  if (showProblems(problems)) {
    m_message->setText(tr("Nothing was set: correct the fields marked."));
    qDebug().noquote() << QStringLiteral("Property form %1 not applied: %2 problems").arg(name).arg(problems.size());
    return;
  }
  QJsonObject result;
  if (!m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("apply_property_form")},
                               {QStringLiteral("name"), name},
                               {QStringLiteral("owner"), owner},
                               {QStringLiteral("values"), given}},
                              &result)) {
    m_message->setText(modelMessage(m_host.lastError()));
    qDebug().noquote() << QStringLiteral("Property form %1 refused: %2").arg(name, logname::text(m_host.lastError()));
    return;
  }
  qDebug().noquote() << QStringLiteral("Property form %1 applied on %2: %3 changed")
                            .arg(name, owner)
                            .arg(result.value(QStringLiteral("changed")).toInt());
  accept();
}

void PropertyFormsDialog::newForm() {
  PropertyFormEditor dialog(m_host, QJsonObject(), m_levels, this);
  qDebug().noquote() << "New Property Form dialog opened";
  prepareModal(&dialog);
  if (execDialog(&dialog) == QDialog::Accepted) {
    loadForms(dialog.savedName());
  }
}

void PropertyFormsDialog::editForm() {
  const QString name = currentForm();
  if (name.isEmpty()) {
    return;
  }
  QJsonObject form;
  try {
    const QJsonObject answer = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_forms")},
                                                           {QStringLiteral("names"), QJsonArray{name}}});
    const QJsonArray forms = answer.value(QStringLiteral("forms")).toArray();
    if (forms.isEmpty()) {
      return;
    }
    form = forms.first().toObject();
  } catch (const std::exception& e) {
    m_message->setText(modelMessage(e.what()));
    return;
  }
  PropertyFormEditor dialog(m_host, form, m_levels, this);
  qDebug().noquote() << QStringLiteral("Edit Property Form dialog opened: %1").arg(name);
  prepareModal(&dialog);
  if (execDialog(&dialog) == QDialog::Accepted) {
    loadForms(dialog.savedName());
  }
}

void PropertyFormsDialog::removeForm() {
  const QString name = currentForm();
  if (name.isEmpty()) {
    return;
  }
  if (m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_property_form")},
                              {QStringLiteral("name"), name}})) {
    qDebug().noquote() << QStringLiteral("Property form removed: %1").arg(name);
    loadForms(QString());
  } else {
    m_message->setText(modelMessage(m_host.lastError()));
  }
}

void PropertyFormsDialog::importForms() {
  const QString start = dialogStartFolder(DialogGroup::Import, m_host.documentFolder());
  const QString path =
      dialogOpenFileName(this, tr("Import Property Forms"), start, tr("Property forms (*.json);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    m_message->setText(tr("Could not read %1: %2").arg(QFileInfo(path).fileName(), file.errorString()));
    return;
  }
  const QString content = QString::fromUtf8(file.readAll());
  QJsonObject result;
  if (!m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("import_property_forms")},
                               {QStringLiteral("text"), content}},
                              &result)) {
    m_message->setText(
        tr("Could not import %1: %2").arg(QFileInfo(path).fileName(), modelMessage(m_host.lastError())));
    qDebug().noquote() << QStringLiteral("Property forms import refused: %1").arg(logname::text(m_host.lastError()));
    return;
  }
  const QJsonArray names = result.value(QStringLiteral("names")).toArray();
  qDebug().noquote() << QStringLiteral("Property forms imported: %1").arg(names.size());
  loadForms(names.isEmpty() ? QString() : names.first().toString());
}

void PropertyFormsDialog::exportForms() {
  QString content;
  try {
    content = m_host.model()
                  .queryObject({{QStringLiteral("query"), QStringLiteral("property_forms")}})
                  .value(QStringLiteral("file"))
                  .toString();
  } catch (const std::exception& e) {
    m_message->setText(modelMessage(e.what()));
    return;
  }
  const QString start = dialogStartFolder(DialogGroup::Export, m_host.documentFolder());
  const QString path = dialogSaveFileName(this, tr("Export Property Forms"), start + QStringLiteral("/Property forms.json"),
                                          tr("Property forms (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(content.toUtf8()) < 0 || !file.commit()) {
    m_message->setText(tr("Could not write %1: %2").arg(QFileInfo(path).fileName(), file.errorString()));
    return;
  }
  qDebug().noquote() << QStringLiteral("Property forms exported: %1").arg(m_form->count());
}

void PropertyFormsDialog::updateButtons() {
  const bool chosen = !currentForm().isEmpty();
  m_edit->setEnabled(chosen);
  m_remove->setEnabled(chosen);
  m_export->setEnabled(m_form->count() > 0);
  m_apply->setEnabled(chosen && m_owner->count() > 0);
}

} // namespace mitcad
