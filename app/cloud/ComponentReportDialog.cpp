// SPDX-License-Identifier: MIT
#include "ComponentReportDialog.hpp"

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "CloudCommunity.hpp"

namespace mitcad {
namespace {

QLineEdit* field(const char* name, int maxLength) {
  auto* edit = new QLineEdit;
  edit->setObjectName(QLatin1String(name));
  edit->setMaxLength(maxLength);
  return edit;
}

} // namespace

ComponentReportDialog::ComponentReportDialog(CloudCommunity* cloud, const QString& library, const QString& component,
                                             const QString& name, const QString& size, QWidget* parent)
    : QDialog(parent), m_cloud(cloud), m_library(library), m_component(component), m_account(cloud->hasAccount()) {
  setWindowTitle(tr("Report Component"));
  auto* layout = new QVBoxLayout(this);
  auto* heading = new QLabel(QStringLiteral("<b>%1</b>").arg(name.toHtmlEscaped()));
  heading->setTextFormat(Qt::RichText);
  heading->setWordWrap(true);
  layout->addWidget(heading);
  auto* intro = new QLabel(tr("A person reads every report. Tell what is wrong with the component, or what breaks "
                              "the content rules of MitCad Cloud."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  m_form = new QFormLayout;
  m_reason = new QComboBox;
  m_reason->setObjectName(QStringLiteral("componentReportReason"));
  m_reason->setPlaceholderText(tr("Choose what is wrong"));
  for (const auto& [reason, words] : cloudlibrary::reportReasons()) {
    m_reason->addItem(words, reason);
  }
  m_reason->setCurrentIndex(-1);
  m_reason->setToolTip(tr("What is wrong with the component"));
  m_form->addRow(tr("&What is wrong:"), m_reason);
  m_row = field("componentReportSize", 120);
  m_row->setText(size);
  m_row->setToolTip(tr("The size it is wrong at, such as M5x16; empty for every size"));
  m_form->addRow(tr("Si&ze:"), m_row);
  m_dimension = field("componentReportDimension", 120);
  m_dimension->setToolTip(tr("The dimension that is wrong, such as the head's height"));
  m_form->addRow(tr("Di&mension:"), m_dimension);
  m_standardValue = field("componentReportStandardValue", 120);
  m_standardValue->setToolTip(tr("What the standard gives for it, with its unit"));
  m_form->addRow(tr("In the s&tandard:"), m_standardValue);
  m_modelValue = field("componentReportModelValue", 120);
  m_modelValue->setToolTip(tr("What the component has, with its unit"));
  m_form->addRow(tr("In the com&ponent:"), m_modelValue);
  m_details = new QPlainTextEdit;
  m_details->setObjectName(QStringLiteral("componentReportDetails"));
  m_details->setTabChangesFocus(true);
  m_details->setMinimumHeight(5 * m_details->fontMetrics().lineSpacing());
  m_details->setToolTip(tr("What is wrong, as precisely as you can"));
  m_form->addRow(tr("&Details:"), m_details);
  m_name = field("componentReportName", 200);
  m_name->setToolTip(tr("Optional, but for a copyright notice"));
  m_form->addRow(tr("Your &name:"), m_name);
  m_email = field("componentReportEmail", 320);
  m_email->setToolTip(tr("Where the decision is sent; optional, but for a copyright notice"));
  m_form->addRow(tr("Your &e-mail:"), m_email);
  m_form->setRowVisible(m_name, !m_account);
  m_form->setRowVisible(m_email, !m_account);
  layout->addLayout(m_form, 1);
  m_goodFaith = new QCheckBox(tr("I &believe in good faith that this report is accurate and complete"));
  m_goodFaith->setObjectName(QStringLiteral("componentReportGoodFaith"));
  layout->addWidget(m_goodFaith);
  m_state = new QLabel;
  m_state->setObjectName(QStringLiteral("componentReportState"));
  m_state->setWordWrap(true);
  // Two lines kept for it: the buttons stay where they are as it changes.
  m_state->setMinimumHeight(2 * m_state->fontMetrics().lineSpacing());
  m_state->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  layout->addWidget(m_state);
  auto* buttons = new QDialogButtonBox;
  m_send = new QPushButton(tr("&Send Report"));
  m_send->setObjectName(QStringLiteral("componentReportSend"));
  m_cancel = new QPushButton(tr("Cancel"));
  buttons->addButton(m_send, QDialogButtonBox::AcceptRole);
  buttons->addButton(m_cancel, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_send);
  layout->addWidget(buttons);
  mac::styleDialog(this);
  connect(m_reason, &QComboBox::currentIndexChanged, this, &ComponentReportDialog::follow);
  connect(m_details, &QPlainTextEdit::textChanged, this, &ComponentReportDialog::follow);
  for (QLineEdit* edit : {m_name, m_email}) {
    connect(edit, &QLineEdit::textChanged, this, &ComponentReportDialog::follow);
  }
  connect(m_goodFaith, &QCheckBox::toggled, this, &ComponentReportDialog::follow);
  connect(m_send, &QPushButton::clicked, this, &ComponentReportDialog::send);
  connect(m_cancel, &QPushButton::clicked, this, &ComponentReportDialog::reject);
  follow();
  resize(560, sizeHint().height());
  m_reason->setFocus();
  qInfo().noquote() << QStringLiteral("Component report shown: %1/%2").arg(m_library, m_component);
}

cloudlibrary::Report ComponentReportDialog::report() const {
  cloudlibrary::Report report;
  report.reason = m_reason->currentIndex() < 0 ? QString() : m_reason->currentData().toString();
  report.details = m_details->toPlainText();
  report.row = m_row->text();
  report.dimension = m_dimension->text();
  report.standardValue = m_standardValue->text();
  report.modelValue = m_modelValue->text();
  report.name = m_name->text();
  report.email = m_email->text();
  report.goodFaith = m_goodFaith->isChecked();
  return report;
}

void ComponentReportDialog::follow() {
  if (m_sending) {
    return;
  }
  const cloudlibrary::Report now = report();
  const bool dimensions = now.reason == QLatin1String("wrong_dimensions");
  for (QLineEdit* edit : {m_row, m_dimension, m_standardValue, m_modelValue}) {
    m_form->setRowVisible(edit, dimensions);
  }
  const QString missing = cloudlibrary::reportMissing(now, m_account);
  showState(missing, false);
  m_send->setEnabled(missing.isEmpty());
}

void ComponentReportDialog::showState(const QString& text, bool failed) {
  QPalette colors = palette();
  if (failed) {
    colors.setColor(QPalette::WindowText, errorColor());
  }
  m_state->setPalette(colors);
  m_state->setText(text);
}

void ComponentReportDialog::send() {
  const cloudlibrary::Report now = report();
  if (m_sending || !cloudlibrary::reportMissing(now, m_account).isEmpty()) {
    return;
  }
  m_sending = true;
  m_send->setEnabled(false);
  m_cancel->setEnabled(false);
  showState(tr("Sending the report…"), false);
  const QPointer<ComponentReportDialog> self = this;
  m_cloud->command(cloudlibrary::reportCommand(m_cloud->service(), m_library, m_component, now, m_account),
                   [self, reason = now.reason](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     self->m_sending = false;
                     self->m_cancel->setEnabled(true);
                     const QString error = cloudlibrary::errorText(answer);
                     if (!error.isEmpty()) {
                       qInfo().noquote() << QStringLiteral("Component report failed: %1").arg(logname::text(error));
                       self->m_send->setEnabled(true);
                       self->showState(tr("Could not send the report. %1").arg(error), true);
                       return;
                     }
                     qInfo().noquote() << QStringLiteral("Component report sent: %1/%2, %3%4")
                                              .arg(self->m_library, self->m_component, reason,
                                                   self->m_account ? QString() : QStringLiteral(" without an account"));
                     self->accept();
                   });
}

void ComponentReportDialog::reject() {
  if (!m_sending) {
    QDialog::reject();
  }
}

QString ComponentReportDialog::sentText() const {
  if (m_account) {
    return tr("The report is sent. A person reviews it; the decision comes to your notifications in MitCad Cloud.");
  }
  if (!m_email->text().trimmed().isEmpty()) {
    return tr("The report is sent. A person reviews it; the decision comes by e-mail.");
  }
  return tr("The report is sent. A person reviews it.");
}

} // namespace mitcad
