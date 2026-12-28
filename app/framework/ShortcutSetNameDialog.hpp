// SPDX-License-Identifier: MIT
#pragma once

// Keyboard Shortcuts' Save As… (mitcad#7316, GitHub mitcad/Mitcad#2006): the
// name of a new shortcut set, checked while it is typed. Why it cannot be
// used stands under the field, and Save is disabled until it can.

#include <QDialog>
#include <QString>
#include <QStringList>

class QLabel;
class QLineEdit;
class QPushButton;

namespace mitcad {

class ShortcutSetNameDialog : public QDialog {
public:
  // `proposed` stands in the field, selected; `taken` are the names of the
  // sets there are. `reason` says above the field why a set is asked for
  // (an edit of MitCad Default); empty: nothing.
  ShortcutSetNameDialog(const QString& proposed, QStringList taken, const QString& reason, QWidget* parent);

  // The name as the set gets it.
  QString name() const;

private:
  void check();

  QStringList m_taken;
  QLineEdit* m_name = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_save = nullptr;
};

} // namespace mitcad
