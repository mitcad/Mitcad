// SPDX-License-Identifier: MIT
#include "CommunityInsertDialog.hpp"

#include <QDialogButtonBox>
#include <QLineEdit>
#include <QListWidget>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../platform/MacDialogs.hpp"
#include "CloudCommunity.hpp"
#include "CommunityPicker.hpp"

namespace mitcad {

CommunityInsertDialog::CommunityInsertDialog(CloudCommunity* cloud, QWidget* parent) : QDialog(parent) {
  // Titled as its command.
  setWindowTitle(tr("Insert from Community"));
  resize(980, 620);
  auto* layout = new QVBoxLayout(this);
  m_picker = new CommunityPicker(cloud);
  layout->addWidget(m_picker, 1);
  auto* buttons = new QDialogButtonBox;
  m_primary = new QPushButton(tr("&Insert"));
  m_primary->setObjectName(QStringLiteral("communityPrimary"));
  auto* close = new QPushButton(tr("Close"));
  buttons->addButton(m_primary, QDialogButtonBox::AcceptRole);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, m_primary, true);
  layout->addWidget(buttons);
  m_primary->setEnabled(false);
  connect(m_picker, &CommunityPicker::actionChanged, this, &CommunityInsertDialog::setPrimary);
  // A double click on a card does what the button does.
  if (auto* cards = m_picker->findChild<QListWidget*>(QStringLiteral("communityResults"))) {
    connect(cards, &QListWidget::itemActivated, this, [this] {
      if (m_primary->isEnabled()) {
        primary();
      }
    });
  }
  connect(m_primary, &QPushButton::clicked, this, &CommunityInsertDialog::primary);
  connect(close, &QPushButton::clicked, this, &QDialog::reject);
  mac::styleDialog(this);
  // Nothing is asked of MitCad Cloud before the window opens.
  m_picker->activate();
  setPrimary();
  if (auto* field = m_picker->findChild<QLineEdit*>(QStringLiteral("communitySearch"))) {
    field->setFocus();
  }
}

void CommunityInsertDialog::setPrimary() {
  const CommunityPicker::Action action = m_picker->action();
  const bool signIn = action == CommunityPicker::Action::SignIn;
  m_primary->setText(signIn ? tr("&Sign In…") : tr("&Insert"));
  m_primary->setToolTip(signIn ? tr("Sign in to MitCad Cloud with your account in the browser")
                               : tr("Copy the part into your MitCad Cloud projects and place it in the design, linked"));
  m_primary->setEnabled(action != CommunityPicker::Action::None);
  const QString state = QStringLiteral("%1%2").arg(signIn ? QStringLiteral("Sign In") : QStringLiteral("Insert"),
                                                  action == CommunityPicker::Action::None ? QStringLiteral(" (off)")
                                                                                          : QString());
  if (state != m_logged) {
    m_logged = state;
    qInfo().noquote() << QStringLiteral("Insert from Community button: %1").arg(state);
  }
}

void CommunityInsertDialog::primary() {
  if (!m_primary->isEnabled()) {
    return;
  }
  // Sign In… stays in the window; Insert closes it with the choice, the
  // main window fetching and inserting the part.
  if (m_picker->action() == CommunityPicker::Action::SignIn) {
    m_picker->signIn();
    return;
  }
  if (m_picker->action() != CommunityPicker::Action::Insert) {
    return;
  }
  m_choice = Choice{m_picker->publication(), m_picker->meta(), m_picker->licence(), m_picker->design()};
  qInfo().noquote() << QStringLiteral("Insert from Community: insert %1 (%2)")
                           .arg(m_choice->publication.shortId,
                                m_choice->licence.isEmpty() ? QStringLiteral("its license") : m_choice->licence);
  accept();
}

} // namespace mitcad
