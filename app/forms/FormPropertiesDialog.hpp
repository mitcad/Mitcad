// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

class QCheckBox;
class QComboBox;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QTreeWidget;

namespace mitcad {

// Form Properties… (mitcad#2691, docs/parameter-forms.md; app/COMMANDS.md
// "Parameter forms"): how a user parameter or a parameter group shows on
// the design's form, from Edit Parameters' context menus (a parameter's or
// a group's row, a field or a section of the Form tab).
//
// - A parameter, in the group's order (mitcad#2691): Label, Help, Widget
//   (Automatic, which names the control it gives, Field, Slider, Check
//   box, Drop-down, Pictures), Visible when (with the Formula Editor;
//   "Always shown" while empty); Type (Automatic, which names the type it
//   gives, Number, Integer, Boolean, Choice, Text), Formula (with the
//   Formula Editor), By formula (the value is the formula's; off keeps the
//   value as a constant); Published (as its group, which says what that
//   gives, published, not published), Per occurrence (where the design is
//   inserted, each occurrence keeps its own value, `per_occurrence`); and
//   for a choice its values with a label and a picture each.
// - A group: Label, Help, Icon (an icon of the app), Starts collapsed,
//   Visible when; Published (as its parent group, which says what that
//   gives, published, not published); and the order of its own parameters
//   (by their labels, the names in the tooltips) and of its subgroups on
//   the form, dragged in their lists or moved by the Move Up and Move Down
//   beside each list, enabled while a row that can move is selected.
//
// The fields share one column, at most 400 px wide, each followed by its
// fx button or that button's room; the rows keep their height in a taller
// dialog, the room left goes under them (or to a choice's values), and
// the buttons stay at the bottom.
//
// OK gives the commands of what changed (commands()); the owner runs them
// as one undo step. Logged: "Form properties of <name> opened", and
// "Form properties of <name>: <commands>" (or "nothing changed") at OK.
class FormPropertiesDialog : public QDialog {
  Q_OBJECT

public:
  enum class Kind { Parameter, Group };

  // `item`: a user parameter's entry of the `parameters` query with
  // "group_published" (whether its group publishes it, its parents' choice
  // included; absent for a parameter of no group) added, or a group's
  // entry of the `parameter_groups` query with "parameters" (its own
  // parameters' names in their form order), "parameter_labels" (their
  // labels by name, where they have one), "subgroups" (its subgroups' own
  // names in their order) and "parent_published" (whether its parent
  // groups publish it) added.
  FormPropertiesDialog(Kind kind, const QJsonObject& item, QWidget* parent = nullptr);

  // The commands for what changed: a parameter's one `set_parameter`; a
  // group's `set_parameter_group_properties` and `order_parameter_group`.
  // Empty when nothing changed.
  QJsonArray commands() const;
  // The parameter's name or the group's path.
  QString subject() const { return m_subject; }
  Kind kind() const { return m_kind; }

  void accept() override;

private:
  void buildParameter(const QJsonObject& parameter);
  void buildGroup(const QJsonObject& group);
  // Edit Formula for a field of the dialog (Visible when, Formula).
  void editFormula(QLineEdit* field, const QString& label, const QString& unit, bool own);
  QJsonArray parameterCommands() const;
  QJsonArray groupCommands() const;
  void moveInOrder(QListWidget* list, int by);

  Kind m_kind;
  QString m_subject;
  QJsonObject m_item;
  // Both.
  QLineEdit* m_label = nullptr;
  QPlainTextEdit* m_help = nullptr;
  QLineEdit* m_visibleWhen = nullptr;
  QComboBox* m_published = nullptr;
  int m_publishedAtStart = 0;
  // A parameter's.
  QComboBox* m_type = nullptr;
  int m_typeAtStart = 0;
  QComboBox* m_widget = nullptr;
  int m_widgetAtStart = 0;
  QLineEdit* m_formula = nullptr;
  QCheckBox* m_byFormula = nullptr;
  QCheckBox* m_perOccurrence = nullptr;
  QTreeWidget* m_values = nullptr;
  // A formula's limits as its Formula Editor set them.
  QJsonObject m_formulaLimits;
  // A group's.
  QComboBox* m_icon = nullptr;
  QCheckBox* m_collapsed = nullptr;
  QListWidget* m_parameterOrder = nullptr;
  QListWidget* m_subgroupOrder = nullptr;
  QStringList m_parametersAtStart;
  QStringList m_subgroupsAtStart;
};

} // namespace mitcad
