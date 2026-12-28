// SPDX-License-Identifier: MIT
#include "ShortcutSetNameDialog.hpp"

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
#include "ShortcutSets.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

constexpr int kLongestName = 60;

struct Text {
  Q_DECLARE_TR_FUNCTIONS(ShortcutSetNameDialog)
};

} // namespace

ShortcutSetNameDialog::ShortcutSetNameDialog(const QString& proposed, QStringList taken, const QString& reason,
                                             QWidget* parent)
    : QDialog(parent), m_taken(std::move(taken)) {
  setObjectName(QStringLiteral("shortcutSetNameDialog"));
  setWindowTitle(Text::tr("Save Shortcut Set As"));
  auto* form = new QFormLayout(this);
  const auto wrapped = [] {
    auto* label = new QLabel;
    label->setWordWrap(true);
    label->setAlignment(Qt::AlignLeft | Qt::AlignTop);
    // Room for two lines, so that the buttons stay where they are while a
    // name is typed.
    const QFontMetrics metrics(label->font());
    label->setMinimumHeight(2 * metrics.lineSpacing());
    label->setMinimumWidth(50 * metrics.averageCharWidth());
    return label;
  };
  if (!reason.isEmpty()) {
    QLabel* why = wrapped();
    why->setObjectName(QStringLiteral("shortcutSetNameReason"));
    why->setText(reason);
    form->addRow(why);
  }
  m_name = new QLineEdit(proposed);
  m_name->setObjectName(QStringLiteral("shortcutSetName"));
  m_name->setMaxLength(kLongestName);
  m_name->setToolTip(Text::tr("The name that Keyboard Shortcuts lists the set by"));
  form->addRow(Text::tr("Name"), m_name);
  m_message = wrapped();
  m_message->setObjectName(QStringLiteral("shortcutSetNameMessage"));
  form->addRow(m_message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel);
  m_save = buttons->button(QDialogButtonBox::Save);
  m_save->setObjectName(QStringLiteral("shortcutSetNameSave"));
  form->addRow(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_name, &QLineEdit::textChanged, this, [this] { check(); });
  mac::styleDialogButtons(buttons, m_save, true);
  mac::styleDialog(this);
  check();
  m_name->selectAll();
  m_name->setFocus();
}

QString ShortcutSetNameDialog::name() const { return shortcutSetNameOf(m_name->text()); }

void ShortcutSetNameDialog::check() {
  const ShortcutSetNameProblem problem = shortcutSetNameProblem(m_name->text(), m_taken);
  if (problem == ShortcutSetNameProblem::Taken) {
    setErrorStyleSheet(m_message);
    m_message->setText(Text::tr("There is a shortcut set with this name already. Type another name."));
  } else {
    // Not typed yet: what to do next, no error.
    setRoleStyleSheet(m_message, ColorRole::TextSecondary);
    m_message->setText(problem == ShortcutSetNameProblem::Blank ? Text::tr("Type a name for the shortcut set.")
                                                                : QString());
  }
  m_name->setAccessibleDescription(m_message->text());
  m_save->setEnabled(problem == ShortcutSetNameProblem::None);
  qDebug().noquote() << QStringLiteral("Shortcut set name: %1")
                            .arg(problem == ShortcutSetNameProblem::Taken   ? QStringLiteral("taken")
                                 : problem == ShortcutSetNameProblem::Blank ? QStringLiteral("blank")
                                                                            : QStringLiteral("free"));
}

} // namespace mitcad
