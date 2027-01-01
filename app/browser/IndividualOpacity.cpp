// SPDX-License-Identifier: MIT
// Individual Opacity… in a component's Browser menu (mitcad#8085, GitHub
// mitcad/Mitcad#2128; app/command-notes/inactive-opacity.md): asks how opaque
// the component is drawn while it is inactive. OK sets it, Use Global clears
// it, Cancel leaves it.
#include "BrowserController.hpp"

#include <optional>

#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QPushButton>
#include <QSpinBox>

#include "../framework/Dialogs.hpp"
#include "../framework/InactiveOpacity.hpp"
#include "../platform/MacDialogs.hpp"
#include "DocumentHost.hpp"

namespace mitcad {

void BrowserController::editIndividualOpacity(const QString& component) {
  const std::optional<int> own = m_host.individualOpacity(component);
  QDialog dialog(m_window);
  dialog.setWindowTitle(tr("Individual Opacity of %1").arg(m_snapshot.componentName(component)));
  auto* form = new QFormLayout(&dialog);
  auto* percent = new QSpinBox;
  percent->setObjectName(QStringLiteral("individualOpacity"));
  percent->setRange(InactiveOpacity::kMin, InactiveOpacity::kMax);
  percent->setSingleStep(5);
  percent->setSuffix(tr(" %"));
  percent->setValue(own.value_or(m_host.globalOpacity()));
  percent->setToolTip(tr("How opaque the component is drawn in all its places while another component is active"));
  auto* label = new QLabel(tr("Individual opacity:"));
  label->setBuddy(percent);
  form->addRow(label, percent);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* useGlobal = buttons->addButton(tr("Use Global"), QDialogButtonBox::ResetRole);
  useGlobal->setObjectName(QStringLiteral("individualOpacityUseGlobal"));
  useGlobal->setAutoDefault(false);
  useGlobal->setEnabled(own.has_value());
  useGlobal->setToolTip(own ? tr("Draws the component with Global opacity from Preferences again")
                            : tr("The component has no opacity of its own"));
  form->addRow(buttons);
  mac::styleDialogButtons(buttons, nullptr, true);
  mac::styleDialog(&dialog);
  bool global = false;
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(useGlobal, &QPushButton::clicked, &dialog, [&dialog, &global] {
    global = true;
    dialog.accept();
  });
  percent->setFocus();
  percent->selectAll();
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  m_host.setIndividualOpacity(component, global ? std::nullopt : std::optional<int>(percent->value()));
}

} // namespace mitcad
