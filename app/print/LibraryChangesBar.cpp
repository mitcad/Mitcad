// SPDX-License-Identifier: MIT
#include "LibraryChangesBar.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QCoreApplication>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QToolButton>

#include "../framework/Theme.hpp"

namespace mitcad {

LibraryChangesBar::LibraryChangesBar(QWidget* parent) : QWidget(parent) {
  auto* row = new QHBoxLayout(this);
  row->setContentsMargins(0, 0, 0, 0);
  m_text = new QLabel;
  m_text->setObjectName(QStringLiteral("settingsChanges"));
  m_text->setWordWrap(true);
  setRoleStyleSheet(m_text, ColorRole::TextSecondary);
  m_resetAll = new QPushButton(QCoreApplication::translate("mitcad::SettingsForm", "Reset All"));
  m_resetAll->setObjectName(QStringLiteral("settingsResetAll"));
  m_resetAll->setAutoDefault(false);
  row->addWidget(m_text, 1);
  row->addWidget(m_resetAll);
  hide();
}

void LibraryChangesBar::setChanges(const LibraryChanges& changes) { m_text->setText(changes.summary()); }

QString LibraryChangesBar::text() const { return m_text->text(); }

QCheckBox* makeChangedOnlyBox() {
  auto* box = new QCheckBox(QCoreApplication::translate("mitcad::SettingsForm", "Changed only"));
  box->setObjectName(QStringLiteral("settingsChangedOnly"));
  box->setLayoutDirection(Qt::RightToLeft);
  box->hide();
  return box;
}

QToolButton* makeResetValueButton() {
  auto* button = new QToolButton;
  button->setText(QStringLiteral("↺"));
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::NoFocus);
  button->setFixedWidth(24);
  return button;
}

void markChangedName(QLabel* label, const QString& title, bool changed, bool compared, int least, int most) {
  QFont font = label->font();
  font.setBold(true);
  const int width = compared ? QFontMetrics(font).horizontalAdvance(title) + 2 : 0;
  if (label->font().bold() != changed) {
    font.setBold(changed);
    label->setFont(font);
  }
  label->setMaximumWidth(std::max(most, width));
  label->setMinimumWidth(std::max(least, width));
}

} // namespace mitcad
