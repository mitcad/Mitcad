// SPDX-License-Identifier: MIT
#include "PickerComboBox.hpp"

#include "Application.hpp"

#include <algorithm>

#include <QEvent>
#include <QFontMetrics>
#include <QIcon>
#include <QImage>
#include <QKeyEvent>
#include <QObject>
#include <QPainter>
#include <QPen>
#include <QPixmap>
#include <QPoint>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionComboBox>
#include <QStylePainter>
#include <QWheelEvent>
#include <QtLogging>

#include "Appearances.hpp"

namespace mitcad {
namespace {

// The size of an option's swatch in a choice's picker, in pixels
// (mitcad#1141; the Material tool's picker's too).
constexpr int kPickerSwatch = 32;

} // namespace

QImage materialSwatch(const QColor& color) {
  constexpr int size = 32;
  QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  const QColor fill = color.isValid() ? color : Appearance().baseColor;
  painter.setBrush(fill);
  painter.setPen(QPen(fill.darker(140), 1));
  const double edge = 1.5;
  painter.drawRoundedRect(QRectF(edge, edge, size - 2 * edge, size - 2 * edge), size / 6.0, size / 6.0);
  return image;
}

MiddleElideComboBox::MiddleElideComboBox(QWidget* parent) : QComboBox(parent) {
  setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  setMinimumContentsLength(8);
}

void MiddleElideComboBox::paintEvent(QPaintEvent*) {
  QStylePainter painter(this);
  QStyleOptionComboBox option;
  initStyleOption(&option);
  painter.drawComplexControl(QStyle::CC_ComboBox, option);
  const QRect field = style()->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, this);
  const int icon = option.currentIcon.isNull() ? 0 : option.iconSize.width() + 4;
  option.currentText = fontMetrics().elidedText(shownText(), m_elide, std::max(0, field.width() - icon));
  painter.drawControl(QStyle::CE_ComboBoxLabel, option);
  if (!m_logPrefix.isEmpty() && option.currentText != m_loggedText) {
    m_loggedText = option.currentText;
    qDebug().noquote() << QStringLiteral("%1: %2").arg(m_logPrefix, m_loggedText);
  }
}

void MiddleElideComboBox::setElideMode(Qt::TextElideMode mode) {
  m_elide = mode;
  update();
}

void MiddleElideComboBox::setShownLog(const QString& prefix) {
  m_logPrefix = prefix;
  m_loggedText.clear();
  update();
}

void FilledComboBox::optionsChanged() {
  m_least = QSize();
  updateGeometry();
}

void FilledComboBox::changeEvent(QEvent* event) {
  // Another font or style has other widths.
  m_least = QSize();
  QComboBox::changeEvent(event);
}

QSize FilledComboBox::minimumSizeHint() const {
  if (m_least.isValid()) {
    return m_least;
  }
  // As QComboBox measures its options, a text's advance counted too: it can
  // be wider than what the text paints.
  const QFontMetrics metrics = fontMetrics();
  int width = count() == 0 ? 7 * metrics.horizontalAdvance(QLatin1Char('x')) : 0;
  int height = std::max(metrics.height(), 14) + 2;
  for (int i = 0; i < count(); ++i) {
    if (itemData(i).toString().startsWith(choiceHeadingPrefix())) {
      continue; // not a choice: the closed field never shows it
    }
    const QString text = itemText(i);
    int needed = std::max(metrics.horizontalAdvance(text), metrics.boundingRect(text).width());
    if (!itemIcon(i).isNull()) {
      needed += iconSize().width() + 4;
      height = std::max(height, iconSize().height() + 2);
    }
    width = std::max(width, needed);
  }
  QStyleOptionComboBox option;
  initStyleOption(&option);
  m_least = style()->sizeFromContents(QStyle::CT_ComboBox, &option, QSize(width, height), this);
  return m_least;
}

PickerComboBox::PickerComboBox(const QString& label, QWidget* parent) : MiddleElideComboBox(parent), m_label(label) {
  Application::keepFieldWheelHandling(*this);
}

void PickerComboBox::setRows(const QVector<ChoicePickerRow>& rows) {
  m_rows.clear();
  for (const ChoicePickerRow& row : rows) {
    m_rows.insert(row.value, row);
  }
  update();
}

QString PickerComboBox::shownText() const {
  const QString shortLabel = m_rows.value(currentData().toString()).shortLabel;
  return shortLabel.isEmpty() ? currentText() : shortLabel;
}

void PickerComboBox::logShown(const QString& command, const QString& key) {
  const QString line = QStringLiteral("Panel %1 input %2 shows: %3").arg(command, key, shownText());
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
}

void PickerComboBox::showPopup() {
  if (m_picker != nullptr && m_picker->isVisible()) {
    return; // open already
  }
  const QString chosenValue = currentData().toString();
  QVector<PickerEntry> entries;
  bool lineAbove = false;
  for (int i = 0; i < count(); ++i) {
    const QString value = itemData(i).toString();
    if (isChoiceSeparator(value)) {
      lineAbove = true;
      continue;
    }
    if (value.startsWith(choiceHeadingPrefix())) {
      continue; // the rows carry the headings
    }
    const auto found = m_rows.constFind(value);
    const bool known = found != m_rows.constEnd();
    PickerEntry entry;
    entry.value = value;
    entry.name = known && !found->shortLabel.isEmpty() ? found->shortLabel : itemText(i);
    entry.section = known ? found->heading : QString();
    // The option's picture as its swatch (InputDef::choiceImage,
    // mitcad#1141: Send to Slicer's materials).
    const QIcon icon = itemIcon(i);
    if (!icon.isNull()) {
      entry.swatch = icon.pixmap(QSize(kPickerSwatch, kPickerSwatch)).toImage();
    }
    entry.tooltip = itemText(i);
    entry.tag = known ? found->tag : QString();
    entry.search = known ? QStringList{itemText(i), found->heading, found->search}.join(QLatin1Char(' ')) : itemText(i);
    entry.checked = value == chosenValue;
    entry.lineBefore = lineAbove;
    lineAbove = false;
    entries.append(entry);
  }
  QPointer<PickerComboBox> self(this);
  m_picker = LibraryPicker::open(this, QObject::tr("%1 Picker").arg(m_label), QStringLiteral("%1 picker").arg(m_label),
                                 entries, chosenValue, mapToGlobal(QPoint(0, height())),
                                 [self](const QString& value) {
                                   if (self != nullptr) {
                                     self->choose(value);
                                   }
                                 },
                                 objectName(), width());
}

void PickerComboBox::wheelEvent(QWheelEvent* event) {
  // Not QComboBox's: it steps the closed field's choice and reports each
  // step as chosen (mitcad#2924). Ignored, the wheel scrolls the parent.
  event->ignore();
}

void PickerComboBox::keyPressEvent(QKeyEvent* event) {
  const int key = event->key();
  // Alt+Down opens the list in QComboBox; Alt+Up steps it as Up does.
  const bool steps = (key == Qt::Key_Down && !event->modifiers().testFlag(Qt::AltModifier)) || key == Qt::Key_Up ||
                     key == Qt::Key_PageUp || key == Qt::Key_PageDown || key == Qt::Key_Home || key == Qt::Key_End;
  // QComboBox's search by the typed text chooses the row found.
  const QString text = event->text();
  const bool typed = key != Qt::Key_Space && !text.isEmpty() && text.at(0).isPrint();
  if (steps || typed) {
    event->ignore();
    return;
  }
  MiddleElideComboBox::keyPressEvent(event); // Space, F4, Alt+Down: showPopup
}

void PickerComboBox::choose(const QString& value) {
  const int at = findData(value);
  if (at < 0) {
    return;
  }
  setCurrentIndex(at);
  emit activated(at);
}

} // namespace mitcad
