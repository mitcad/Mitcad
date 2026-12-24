// SPDX-License-Identifier: MIT
#include "DraftImageAdjustDialog.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QPushButton>
#include <QSignalBlocker>
#include <QSlider>
#include <QSpinBox>
#include <QStringList>
#include <QVBoxLayout>

namespace mitcad::drawings {
namespace {

const QString kBrightness = QStringLiteral("brightness");
const QString kContrast = QStringLiteral("contrast");
const QString kFade = QStringLiteral("fade");
const QString kMonochrome = QStringLiteral("monochrome");

// The object names of a value's controls, for the tests.
QString sliderName(const QString& key) { return QStringLiteral("imageAdjust%1Slider").arg(key); }
QString numberName(const QString& key) { return QStringLiteral("imageAdjust%1").arg(key); }

// The values as the log says them: "brightness 50, contrast 50, fade 0".
QString valuesText(const QJsonObject& values) {
  QStringList parts;
  for (auto it = values.begin(); it != values.end(); ++it) {
    const QJsonValue value = it.value();
    const QString shown = value.isBool() ? (value.toBool() ? QStringLiteral("yes") : QStringLiteral("no"))
                                         : QString::number(value.toInt());
    parts << QStringLiteral("%1 %2").arg(it.key(), shown);
  }
  return parts.join(QStringLiteral(", "));
}

} // namespace

DraftImageAdjustDialog::DraftImageAdjustDialog(Kind kind, const QJsonObject& start, QWidget* parent)
    : QDialog(parent), m_kind(kind) {
  setObjectName(QStringLiteral("draftImageAdjustDialog"));
  setWindowTitle(kind == Kind::Image ? tr("Image Adjust") : tr("PDF Adjust"));
  auto* column = new QVBoxLayout(this);
  auto* form = new QFormLayout;
  form->setFieldGrowthPolicy(QFormLayout::ExpandingFieldsGrow);
  column->addLayout(form);
  const QJsonObject first = defaults(kind);
  const auto startOf = [&start, &first](const QString& key) {
    return start.value(key).toInt(first.value(key).toInt());
  };
  if (kind == Kind::Image) {
    addValue(form, kBrightness, tr("Brightness"), tr("How light the image is drawn: 50 as its file has it"), 0, 100,
             startOf(kBrightness));
    addValue(form, kContrast, tr("Contrast"), tr("How far its tones are spread: 50 as its file has it"), 0, 100,
             startOf(kContrast));
    addValue(form, kFade, tr("Fade"), tr("How much the image fades into the background: 0 not at all"), 0, 100,
             startOf(kFade));
  } else {
    addValue(form, kFade, tr("Fade"), tr("How much the page fades into the background: 0 not at all"), 0, 80,
             startOf(kFade));
    addValue(form, kContrast, tr("Contrast"), tr("How strongly the page's lines are drawn: 100 as the file has them"),
             20, 100, startOf(kContrast));
    m_monochrome = new QCheckBox(tr("Monochrome"), this);
    m_monochrome->setObjectName(QStringLiteral("imageAdjustMonochrome"));
    m_monochrome->setToolTip(tr("Draws the page in one color, the underlay's own, instead of the page's colors"));
    m_monochrome->setChecked(start.value(kMonochrome).toBool(false));
    form->addRow(QString(), m_monochrome);
    connect(m_monochrome, &QCheckBox::toggled, this, [this] { tell(); });
  }

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel | QDialogButtonBox::Reset, this);
  buttons->setObjectName(QStringLiteral("imageAdjustButtons"));
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("imageAdjustOk"));
  ok->setToolTip(tr("Keeps the values shown, as one step to undo"));
  ok->setDefault(true);
  QPushButton* cancel = buttons->button(QDialogButtonBox::Cancel);
  cancel->setObjectName(QStringLiteral("imageAdjustCancel"));
  cancel->setToolTip(tr("Closes the dialog and puts the values back as they were"));
  QPushButton* reset = buttons->button(QDialogButtonBox::Reset);
  reset->setObjectName(QStringLiteral("imageAdjustReset"));
  reset->setToolTip(kind == Kind::Image ? tr("Sets the values an image has when it is attached")
                                        : tr("Sets the values a PDF page has when it is attached"));
  // Reset keeps the focus where it was, so that editing goes on.
  reset->setAutoDefault(false);
  column->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(reset, &QPushButton::clicked, this, [this] { setValues(defaults(m_kind)); });
  // The values shown first, logged.
  m_logged = valuesText(values());
  qDebug().noquote() << QStringLiteral("Image Adjust dialog opened: %1").arg(m_logged);
}

QJsonObject DraftImageAdjustDialog::defaults(Kind kind) {
  if (kind == Kind::Image) {
    return QJsonObject{{kBrightness, 50}, {kContrast, 50}, {kFade, 0}};
  }
  return QJsonObject{{kFade, 0}, {kContrast, 100}, {kMonochrome, false}};
}

void DraftImageAdjustDialog::addValue(QFormLayout* form, const QString& key, const QString& label, const QString& tip,
                                      int low, int high, int value) {
  auto* row = new QWidget(this);
  auto* line = new QHBoxLayout(row);
  line->setContentsMargins(0, 0, 0, 0);
  QString name = key;
  name[0] = name[0].toUpper();
  auto* slider = new QSlider(Qt::Horizontal, row);
  slider->setObjectName(sliderName(name));
  slider->setRange(low, high);
  slider->setValue(std::clamp(value, low, high));
  slider->setToolTip(tip);
  slider->setAccessibleName(label);
  slider->setMinimumWidth(slider->fontMetrics().averageCharWidth() * 24);
  auto* number = new QSpinBox(row);
  number->setObjectName(numberName(name));
  number->setRange(low, high);
  number->setValue(std::clamp(value, low, high));
  number->setToolTip(tip);
  number->setAccessibleName(label);
  line->addWidget(slider, 1);
  line->addWidget(number);
  form->addRow(label, row);
  // Each follows the other; the change told once, while the slider is
  // dragged too (its tracking), so that the view shows it at once.
  connect(slider, &QSlider::valueChanged, this, [this, number](int v) {
    if (number->value() != v) {
      const QSignalBlocker block(number);
      number->setValue(v);
    }
    tell();
  });
  connect(number, &QSpinBox::valueChanged, this, [this, slider](int v) {
    if (slider->value() != v) {
      const QSignalBlocker block(slider);
      slider->setValue(v);
    }
    tell();
  });
}

QSpinBox* DraftImageAdjustDialog::number(const QString& key) const {
  QString name = key;
  if (!name.isEmpty()) {
    name[0] = name[0].toUpper();
  }
  return findChild<QSpinBox*>(numberName(name));
}

QSlider* DraftImageAdjustDialog::slider(const QString& key) const {
  QString name = key;
  if (!name.isEmpty()) {
    name[0] = name[0].toUpper();
  }
  return findChild<QSlider*>(sliderName(name));
}

QJsonObject DraftImageAdjustDialog::values() const {
  QJsonObject out;
  for (const QString& key : {kBrightness, kContrast, kFade}) {
    if (const QSpinBox* field = number(key)) {
      out.insert(key, field->value());
    }
  }
  if (m_monochrome != nullptr) {
    out.insert(kMonochrome, m_monochrome->isChecked());
  }
  return out;
}

void DraftImageAdjustDialog::setValues(const QJsonObject& values) {
  m_setting = true;
  for (const QString& key : {kBrightness, kContrast, kFade}) {
    QSpinBox* field = number(key);
    if (field != nullptr && values.contains(key)) {
      field->setValue(values.value(key).toInt());
    }
  }
  if (m_monochrome != nullptr && values.contains(kMonochrome)) {
    m_monochrome->setChecked(values.value(kMonochrome).toBool());
  }
  m_setting = false;
  tell();
}

void DraftImageAdjustDialog::tell() {
  if (m_setting) {
    return;
  }
  const QJsonObject now = values();
  const QString line = valuesText(now);
  if (line == m_logged) {
    return;
  }
  m_logged = line;
  qDebug().noquote() << QStringLiteral("Image Adjust dialog values: %1").arg(line);
  emit changed(now);
}

} // namespace mitcad::drawings
