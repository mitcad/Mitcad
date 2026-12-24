// SPDX-License-Identifier: MIT
#pragma once

// Report… on a Community component (mitcad#1962): what is wrong with it, for
// wrong dimensions the size and the dimension with the standard's and the
// model's values, the details in the user's words, and that the report is
// made in good faith. Without an account the name and the e-mail address the
// decision goes to, both optional but for a copyright notice. Send Report is
// off until the report has what it needs, which a line above the buttons
// says; it sends the report to MitCad Cloud, where a person reads it. A
// refused report keeps the dialog open with everything typed.
//
// Logs for the UI tests: "Component report shown: <library>/<component>",
// "Component report sent: <library>/<component>, <reason>" ("without an
// account" after it) and "Component report failed: <words>".

#include <QDialog>
#include <QString>

#include "CloudLibraryData.hpp"

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QPushButton;

namespace mitcad {

class CloudCommunity;

class ComponentReportDialog : public QDialog {
  Q_OBJECT

public:
  // `size`: the size chosen in the window, "" none.
  ComponentReportDialog(CloudCommunity* cloud, const QString& library, const QString& component, const QString& name,
                        const QString& size, QWidget* parent = nullptr);
  // After the report was sent: that a person reviews it, and where the
  // decision comes.
  QString sentText() const;
  // Not while the report is on its way.
  void reject() override;

private:
  cloudlibrary::Report report() const;
  // The rows of the reason chosen, what is still missing, Send Report.
  void follow();
  void showState(const QString& text, bool failed);
  void send();

  CloudCommunity* m_cloud = nullptr;
  QString m_library;
  QString m_component;
  bool m_account = false;
  bool m_sending = false;
  QFormLayout* m_form = nullptr;
  QComboBox* m_reason = nullptr;
  QLineEdit* m_row = nullptr;
  QLineEdit* m_dimension = nullptr;
  QLineEdit* m_standardValue = nullptr;
  QLineEdit* m_modelValue = nullptr;
  QPlainTextEdit* m_details = nullptr;
  QLineEdit* m_name = nullptr;
  QLineEdit* m_email = nullptr;
  QCheckBox* m_goodFaith = nullptr;
  QLabel* m_state = nullptr;
  QPushButton* m_send = nullptr;
  QPushButton* m_cancel = nullptr;
};

} // namespace mitcad
