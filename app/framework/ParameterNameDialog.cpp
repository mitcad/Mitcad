// SPDX-License-Identifier: MIT
#include "ParameterNameDialog.hpp"

#include <utility>

#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QFontMetrics>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QtLogging>

#include "../platform/MacDialogs.hpp"
#include "../platform/MacParameters.hpp"
#include "ExpressionCheck.hpp"
#include "ParameterSuggest.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(ParameterNameDialog)
};

} // namespace

ParameterNameDialog::ParameterNameDialog(const QString& title, const QString& proposed, QSet<QString> taken,
                                         QWidget* parent)
    : QDialog(parent), m_taken(std::move(taken)) {
  setObjectName(QStringLiteral("parameterNameDialog"));
  setWindowTitle(title);
  auto* form = new QFormLayout(this);
  m_name = new QLineEdit(proposed);
  m_name->setObjectName(QStringLiteral("parameterNameField"));
  m_name->setToolTip(Text::tr("The parameter's name: letters, digits and _, starting with a letter or _"));
  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("parameterNameMessage"));
  m_message->setWordWrap(true);
  m_message->setAlignment(Qt::AlignLeft | Qt::AlignTop);
  // Room for a reason of two lines, so that the buttons stay where they
  // are while a name is typed.
  const QFontMetrics metrics(m_message->font());
  m_message->setMinimumHeight(2 * metrics.lineSpacing());
  m_message->setMinimumWidth(56 * metrics.averageCharWidth());
  form->addRow(Text::tr("Name"), m_name);
  form->addRow(m_message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  m_ok->setObjectName(QStringLiteral("parameterNameOk"));
  form->addRow(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_name, &QLineEdit::textChanged, this, [this] { check(); });
  mac::styleParameterForm(this, form);
  mac::styleDialogButtons(buttons, m_ok, true);
  check();
  m_name->selectAll();
  m_name->setFocus();
}

QString ParameterNameDialog::name() const { return typedParameterName(m_name->text(), m_taken).name; }

void ParameterNameDialog::check() {
  const QString typed = m_name->text();
  const TypedParameterName now = typedParameterName(typed, m_taken);
  if (now.name.isEmpty()) {
    // Not typed yet: what to do next, no error.
    setRoleStyleSheet(m_message, ColorRole::TextSecondary);
    m_message->setText(Text::tr("Type a name for the parameter."));
  } else {
    setErrorStyleSheet(m_message);
    m_message->setText(now.problem);
  }
  m_name->setAccessibleDescription(m_message->text());
  // The name marked in the field, as a wrong part of an expression is.
  const int start = now.problem.isEmpty() ? -1 : static_cast<int>(typed.indexOf(now.name));
  markExpressionRange(m_name, start, start < 0 ? -1 : start + static_cast<int>(now.name.size()));
  m_ok->setEnabled(now.isUsable());
  const QString line = QStringLiteral("Parameter name \"%1\": %2; OK %3")
                           .arg(now.name, now.problem.isEmpty() ? QStringLiteral("no problem") : now.problem,
                                now.isUsable() ? QStringLiteral("enabled") : QStringLiteral("disabled"));
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
}

} // namespace mitcad
