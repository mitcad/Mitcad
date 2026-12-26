// SPDX-License-Identifier: MIT
#pragma once

// Make Parameter… (Measure, mitcad#4708) asks for the new parameter's name
// here: the name is checked while it is typed (typedParameterName), the
// reason it cannot be used stands under the field and OK is disabled until
// it can (mitcad#6560, GitHub mitcad/Mitcad#1916). Nothing is sent to the
// model before. Read by the unit test parameter_name_dialog.

#include <QDialog>
#include <QSet>
#include <QString>

class QLabel;
class QLineEdit;
class QPushButton;

namespace mitcad {

class ParameterNameDialog : public QDialog {
public:
  // `proposed` stands in the field, selected; `taken` are the names of the
  // design's parameters and tables.
  ParameterNameDialog(const QString& title, const QString& proposed, QSet<QString> taken, QWidget* parent);

  // The accepted name: of `name = value` typed as in a value field, the
  // part before the `=`.
  QString name() const;

private:
  void check();

  QSet<QString> m_taken;
  QLineEdit* m_name = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_ok = nullptr;
  QString m_logged;
};

} // namespace mitcad
