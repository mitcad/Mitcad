// SPDX-License-Identifier: MIT
#pragma once

// The Quick Select dialog of 2D drafting (mitcad#5453, app/COMMANDS.md "2D
// drafting: the Quick Select and Image Adjust dialogs"): the command line's
// Quick Select (`qselect`) as a dialog, for those who do not know its
// steps. Its choices are the command line's, in its order: Apply to
// (Entire drawing, or Current selection when something is selected),
// Object type (Multiple or a type the space or the selection holds), the
// type's Properties as a list, Operator, Value (chosen from the drawing's
// values where the property has a set of them, such as layers and colors;
// typed otherwise; none for Select All), How to apply (Include in new
// selection or Exclude from new selection) and Append to current
// selection. What each choice offers is the model's answer
// (`drafting_quick_select_choices`), asked again when Apply to, the type or
// the property changes; OK selects through `drafting_select`'s `filter`
// and closes, a refusal is said in the dialog, which stays open.
//
// Logs (for the UI tests): "Quick Select dialog choices: <type or
// Multiple>, <property>, <n> operators, <n> values" when they change,
// "Quick Select dialog filter: <json>" at OK.

#include <functional>

#include <QDialog>
#include <QJsonObject>
#include <QString>

class QButtonGroup;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QRadioButton;

namespace mitcad::drawings {

class DraftQuickSelectDialog : public QDialog {
  Q_OBJECT
public:
  // The model's answer for the choices so far: `asked` holds `scope`,
  // `type` and `property` (each may be left out), the answer is
  // `drafting_quick_select_choices`' (empty when the model refused).
  using Choices = std::function<QJsonObject(const QJsonObject& asked)>;
  // Selects by the filter chosen (`drafting_select`'s `filter`); returns
  // why it was refused, in words, or an empty text when it selected.
  using Select = std::function<QString(const QJsonObject& filter)>;

  DraftQuickSelectDialog(Choices choices, Select select, QWidget* parent = nullptr);

  // The filter the choices make, as `drafting_select` takes it.
  QJsonObject filter() const;

  // The controls, for the tests.
  QComboBox* scopeChoice() const { return m_scope; }
  QComboBox* typeChoice() const { return m_type; }
  QListWidget* propertyList() const { return m_properties; }
  QComboBox* operatorChoice() const { return m_operator; }
  QComboBox* valueChoice() const { return m_valueChoice; }
  QLineEdit* valueField() const { return m_valueField; }
  QRadioButton* excludeChoice() const { return m_exclude; }
  QCheckBox* appendCheck() const { return m_append; }
  QLabel* refusal() const { return m_refusal; }

  // OK: selects; the dialog closes unless the model refused.
  void accept() override;

private:
  // Asks the model again and shows what it offers, the choices kept where
  // they are still offered.
  void refresh();
  void showValueField();
  QString chosenType() const;
  QString chosenProperty() const;
  QString chosenOperator() const;

  Choices m_choices;
  Select m_select;
  QComboBox* m_scope = nullptr;
  QComboBox* m_type = nullptr;
  QListWidget* m_properties = nullptr;
  QComboBox* m_operator = nullptr;
  QComboBox* m_valueChoice = nullptr;
  QLineEdit* m_valueField = nullptr;
  QButtonGroup* m_how = nullptr;
  QRadioButton* m_include = nullptr;
  QRadioButton* m_exclude = nullptr;
  QCheckBox* m_append = nullptr;
  QLabel* m_refusal = nullptr;
  // While the answer is shown: the controls' signals ask nothing.
  bool m_filling = false;
  QString m_logged;
};

} // namespace mitcad::drawings
