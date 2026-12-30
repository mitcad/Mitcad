// SPDX-License-Identifier: MIT
#include "AcceptOverlapDialog.hpp"

#include <algorithm>
#include <cmath>

#include <QButtonGroup>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QFontMetrics>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/LengthUnits.hpp"
#include "../framework/Numbers.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(AcceptOverlapDialog)
};

} // namespace

AcceptOverlapDialog::AcceptOverlapDialog(const QString& about, const AcceptedOverlapChoice& now, bool placed,
                                         bool edited, const QString& unit, QWidget* parent)
    : QDialog(parent), m_given(now), m_unitSize(lengthUnitSize(unit)) {
  setObjectName(QStringLiteral("acceptOverlapDialog"));
  setWindowTitle(edited ? Text::tr("Edit Accepted Overlap") : Text::tr("Accept Overlap"));
  auto* form = new QFormLayout(this);
  auto* what = new QLabel(about);
  what->setObjectName(QStringLiteral("acceptOverlapAbout"));
  what->setTextFormat(Qt::PlainText);
  what->setWordWrap(true);
  what->setMinimumWidth(48 * QFontMetrics(what->font()).averageCharWidth());
  form->addRow(what);

  m_note = new QLineEdit(now.note);
  m_note->setObjectName(QStringLiteral("acceptOverlapNote"));
  m_note->setToolTip(Text::tr("Why the overlap is meant, shown with it in the check: a press fit, a squeezed seal"));
  m_note->setPlaceholderText(Text::tr("H7/p6 press fit", "an example of a note"));
  form->addRow(Text::tr("Note"), m_note);

  if (placed && !edited) {
    auto* choices = new QWidget;
    auto* box = new QVBoxLayout(choices);
    box->setContentsMargins(0, 0, 0, 0);
    auto* only = new QRadioButton(Text::tr("This Placement"));
    only->setObjectName(QStringLiteral("acceptOverlapThis"));
    only->setToolTip(Text::tr("Only the two bodies where they are placed now"));
    m_every = new QRadioButton(Text::tr("Every Placement of Both"));
    m_every->setObjectName(QStringLiteral("acceptOverlapEvery"));
    m_every->setToolTip(Text::tr("The two bodies wherever they are placed, also in placements added later"));
    auto* group = new QButtonGroup(this);
    group->addButton(only);
    group->addButton(m_every);
    (now.every ? m_every : only)->setChecked(true);
    box->addWidget(only);
    box->addWidget(m_every);
    form->addRow(Text::tr("Applies to"), choices);
  }

  m_volume = new DecimalSpinBox;
  m_volume->setObjectName(QStringLiteral("acceptOverlapVolume"));
  m_volume->setDecimals(1);
  m_volume->setRange(0.0, 100000.0);
  m_volume->setSuffix(QStringLiteral(" %"));
  m_volume->setValue(now.volumeLimit);
  m_volume->setToolTip(Text::tr("The overlap is listed again when its volume grows more than this"));
  form->addRow(Text::tr("Volume may grow by"), m_volume);
  m_depth = new DecimalSpinBox;
  m_depth->setObjectName(QStringLiteral("acceptOverlapDepth"));
  // A thousandth of a millimetre in every unit.
  const int decimals = std::clamp(3 + static_cast<int>(std::ceil(std::log10(std::max(m_unitSize, 0.001)))), 0, 8);
  m_depth->setDecimals(decimals);
  m_depth->setRange(0.0, 10000.0 / m_unitSize);
  m_depth->setSingleStep(std::pow(10.0, 1 - decimals));
  m_depth->setSuffix(QLatin1Char(' ') + unit);
  m_depth->setValue(now.depthLimit / m_unitSize);
  m_depth->setToolTip(Text::tr("The overlap is listed again when its depth grows more than this"));
  form->addRow(Text::tr("Depth may grow by"), m_depth);
  m_shownVolume = m_volume->value();
  m_shownDepth = m_depth->value();

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("acceptOverlapOk"));
  if (!edited) {
    ok->setText(Text::tr("Accept", "an overlap"));
  }
  form->addRow(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  mac::styleDialogButtons(buttons, ok, true);
  m_note->setFocus();
  qDebug().noquote() << QStringLiteral("Accept overlap dialog: %1").arg(withPlainSpaces(about));
}

AcceptedOverlapChoice AcceptOverlapDialog::choice() const {
  AcceptedOverlapChoice chosen = m_given;
  chosen.note = m_note->text().trimmed();
  if (m_every != nullptr) {
    chosen.every = m_every->isChecked();
  }
  // The fields round what they show: a value left alone stays as given.
  if (m_volume->value() != m_shownVolume) {
    chosen.volumeLimit = m_volume->value();
  }
  if (m_depth->value() != m_shownDepth) {
    chosen.depthLimit = m_depth->value() * m_unitSize;
  }
  return chosen;
}

} // namespace mitcad
