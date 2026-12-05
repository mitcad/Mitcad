// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QJsonArray>
#include <QJsonValue>
#include <QList>
#include <QString>

class QComboBox;
class QFormLayout;
class QLabel;
class QPushButton;
class QWidget;

namespace mitcad {

class DocumentHost;

// Property Forms (mitcad#3247), opened from Property Sets: the design's
// named forms (the `property_forms` query), one chosen and filled in for
// one of the levels Property Sets shows (`property_form`: the level's
// values, else the defaults). Each field edits one typed property: text
// (kept as typed, a material number's leading zeros too), a number, yes/no
// or one of fixed choices; a required field is marked. Apply checks every
// field first (`property_form` with the values): a blank required field or
// a value that does not fit keeps the whole form from being applied and is
// named beside its field; then `apply_property_form` writes the changed
// values as one undo step. Cancel writes nothing. New… and Edit… define a
// form (its fields in order, each bound to a property set and key, with
// its editor, choices, default and required flag), Remove removes one, and
// Import… and Export… read and write a forms file, so another design
// reuses the forms.
class PropertyFormsDialog : public QDialog {
  Q_OBJECT

public:
  // `levels`: the `property_sets` answer's levels (`owner`, `level`,
  // `name`, `sets`), most specific first; the form is applied to one.
  PropertyFormsDialog(DocumentHost& host, const QJsonArray& levels, QWidget* parent = nullptr);

private:
  // A shown field: its editor's kind and widgets.
  struct Row {
    QString editor;
    QString label;
    QWidget* widget = nullptr;
    QLabel* problem = nullptr;
  };

  // The design's forms in the chooser, `select` chosen (else the one
  // chosen before, else the first).
  void loadForms(const QString& select);
  // The chosen form's fields filled in for the chosen level.
  void fill();
  // The fields' values in the form's order: text, true or false, or null.
  QJsonArray values() const;
  void apply();
  // Marks the fields the model names; false when there is none.
  bool showProblems(const QJsonArray& problems);
  void newForm();
  void editForm();
  void removeForm();
  void importForms();
  void exportForms();
  void updateButtons();
  QString currentForm() const;

  DocumentHost& m_host;
  QJsonArray m_levels;
  QComboBox* m_form = nullptr;
  QComboBox* m_owner = nullptr;
  QWidget* m_fieldsBox = nullptr;
  QFormLayout* m_fields = nullptr;
  QLabel* m_empty = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_new = nullptr;
  QPushButton* m_edit = nullptr;
  QPushButton* m_remove = nullptr;
  QPushButton* m_import = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_apply = nullptr;
  QPushButton* m_cancel = nullptr;
  QList<Row> m_rows;
  bool m_loading = false;
};

} // namespace mitcad
