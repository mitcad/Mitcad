// SPDX-License-Identifier: MIT
// A check box and its label on one line where a panel's rows are stacked:
// see CheckRow.hpp.
#include "CheckRow.hpp"

#include <QCheckBox>
#include <QFontMetrics>
#include <QFormLayout>
#include <QLabel>
#include <QSize>
#include <QString>
#include <QStyle>
#include <QStyleOptionButton>
#include <QWidget>

namespace mitcad {

bool setCheckTextBeside(QFormLayout& form, QLabel& label, QWidget& field, QCheckBox& box, bool beside) {
  int row = -1;
  QFormLayout::ItemRole role = QFormLayout::FieldRole;
  form.getWidgetPosition(&field, &row, &role);
  if (row < 0 || (role == QFormLayout::SpanningRole) == beside) {
    return false;
  }
  // Hidden by its input (setRowVisible), not only as yet unshown with its
  // window: the row put back is shown until told otherwise.
  const bool shown = !(field.isHidden() && field.testAttribute(Qt::WA_WState_ExplicitShowHide));
  // The row's items go, its widgets stay the panel's.
  const QFormLayout::TakeRowResult taken = form.takeRow(row);
  delete taken.labelItem;
  delete taken.fieldItem;
  if (beside) {
    label.hide();
    box.setText(label.text());
    box.setToolTip(label.toolTip());
    form.insertRow(row, &field);
  } else {
    box.setText(QString());
    label.setVisible(shown);
    form.insertRow(row, &label, &field);
  }
  form.setRowVisible(row, shown);
  return true;
}

int checkBoxAloneWidth(const QCheckBox& box) {
  QStyleOptionButton option;
  option.initFrom(&box);
  const QSize empty(0, box.fontMetrics().height());
  return box.style()->sizeFromContents(QStyle::CT_CheckBox, &option, empty, &box).width();
}

} // namespace mitcad
