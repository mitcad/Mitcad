// SPDX-License-Identifier: MIT
#include "ChoiceTileButton.hpp"

#include "KeyboardStop.hpp"
#include "Theme.hpp"

#include <QEvent>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QPalette>
#include <QPixmap>
#include <QResizeEvent>
#include <QSizePolicy>
#include <QStringList>
#include <QVBoxLayout>

#include <algorithm>
#include <utility>

namespace mitcad {

namespace {

// The room round the tile's content and between its picture and its texts.
constexpr int kSideMargin = 6;
constexpr int kEndMargin = 4;
constexpr int kGap = 8;
// A pixel or two a word's advance may differ from what the label lays out
// (bearings, hinting).
constexpr int kWordSlack = 2;

} // namespace

ChoiceTileButton::ChoiceTileButton(std::function<void()> activated, int imageSize, QWidget* parent)
    : QToolButton(parent), m_activated(std::move(activated)), m_imageSize(std::max(1, imageSize)) {
  // A choice tile's persistent outline identifies its selectable content;
  // it is not a tool button bezel (also distinguished by UI style audits).
  setProperty("commandChoiceTile", true);
  setFocusPolicy(Qt::TabFocus);
  keyboardstop::watch(this);
  QSizePolicy policy(QSizePolicy::Expanding, QSizePolicy::Minimum);
  policy.setHeightForWidth(true);
  setSizePolicy(policy);
  auto* box = new QHBoxLayout(this);
  box->setContentsMargins(kSideMargin, kEndMargin, kSideMargin, kEndMargin);
  box->setSpacing(kGap);
  m_image = new QLabel;
  m_image->setFixedSize(m_imageSize, m_imageSize);
  m_image->setAlignment(Qt::AlignCenter);
  m_title = new QLabel;
  m_title->setWordWrap(true);
  m_detail = new QLabel;
  m_detail->setWordWrap(true);
  // Quiet, also on a see-through card (mitcad#6416); the disabled text's
  // colour on a tile that is off.
  m_detail->setForegroundRole(QPalette::PlaceholderText);
  setRoleStyleSheet(m_detail, quietTextRole(), QStringLiteral("QLabel:enabled { color: %1; }"));
  followFont();
  for (QLabel* label : {m_image, m_title, m_detail}) {
    label->setAttribute(Qt::WA_TransparentForMouseEvents);
  }
  // The texts' column gives each label the height for the width it has:
  // QBoxLayout asks a label's heightForWidth at no less than its minimum
  // width, and a wrapped label's own minimum (its widest word as Qt lays it
  // out) may be a pixel or two wider than the room it gets, which would
  // give a label the height of fewer lines than it wraps to at the
  // narrowest row. The tile's least width keeps the words whole instead.
  for (QLabel* label : {m_title, m_detail}) {
    label->setMinimumWidth(1);
  }
  auto* texts = new QVBoxLayout;
  texts->setSpacing(0);
  texts->addStretch(1);
  texts->addWidget(m_title);
  texts->addWidget(m_detail);
  texts->addStretch(1);
  box->addWidget(m_image, 0, Qt::AlignVCenter);
  box->addLayout(texts, 1);
  connect(this, &QToolButton::clicked, this, [this] {
    if (m_activated) {
      m_activated();
    }
  });
}

bool ChoiceTileButton::setTile(const QImage& image, const QString& title, const QString& detail) {
  const qint64 key = image.isNull() ? 0 : image.cacheKey();
  if (m_shown && title == m_title->text() && detail == m_detail->text() && key == m_imageKey) {
    return false;
  }
  m_shown = true;
  m_imageKey = key;
  if (image.isNull()) {
    m_image->clear();
  } else {
    const qreal ratio = devicePixelRatioF();
    QPixmap pixmap = QPixmap::fromImage(
        image.scaled(QSize(m_imageSize, m_imageSize) * ratio, Qt::KeepAspectRatio, Qt::SmoothTransformation));
    pixmap.setDevicePixelRatio(ratio);
    m_image->setPixmap(pixmap);
  }
  m_image->setVisible(!image.isNull());
  m_title->setText(title);
  m_detail->setText(detail);
  m_detail->setVisible(!detail.isEmpty());
  updateGeometry();
  return true;
}

int ChoiceTileButton::besideTexts() const {
  return 2 * kSideMargin + (m_image->isHidden() ? 0 : m_imageSize + kGap);
}

int ChoiceTileButton::longestWord(const QLabel* label) {
  if (label->isHidden() || label->text().isEmpty()) {
    return 0;
  }
  const QFontMetrics metrics = label->fontMetrics();
  int widest = 0;
  for (const QString& word : label->text().split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
    widest = std::max(widest, metrics.horizontalAdvance(word));
  }
  const QMargins margins = label->contentsMargins();
  // Qt's own measure of the widest word too (a wrapped label's minimum size
  // hint), where it lays the word out wider than its advance.
  return std::max(widest + margins.left() + margins.right() + 2 * label->margin(),
                  label->minimumSizeHint().width()) +
         kWordSlack;
}

int ChoiceTileButton::heightForWidth(int width) const {
  const int textWidth = std::max(1, width - besideTexts());
  int texts = std::max(0, m_title->heightForWidth(textWidth));
  if (!m_detail->isHidden()) {
    texts += std::max(0, m_detail->heightForWidth(textWidth));
  }
  const int picture = m_image->isHidden() ? 0 : m_imageSize;
  return std::max({texts, picture, fontMetrics().height()}) + 2 * kEndMargin;
}

int ChoiceTileButton::shownHeight() const {
  return heightForWidth(testAttribute(Qt::WA_Resized) ? width() : minimumSizeHint().width());
}

QSize ChoiceTileButton::minimumSizeHint() const {
  const int least = besideTexts() + std::max(longestWord(m_title), longestWord(m_detail));
  const int at = testAttribute(Qt::WA_Resized) ? std::max(width(), least) : least;
  return {least, heightForWidth(at)};
}

QSize ChoiceTileButton::sizeHint() const {
  // The name and the line under it each on one line where there is room.
  int line = 0;
  for (const QLabel* label : {m_title, m_detail}) {
    if (!label->isHidden() && !label->text().isEmpty()) {
      const QMargins margins = label->contentsMargins();
      line = std::max(line, label->fontMetrics().horizontalAdvance(label->text()) + margins.left() +
                                margins.right() + 2 * label->margin() + kWordSlack);
    }
  }
  const int width = std::max(besideTexts() + line, minimumSizeHint().width());
  return {width, shownHeight()};
}

bool ChoiceTileButton::event(QEvent* event) {
  // Enter and Space open it rather than confirming the command (the main
  // window's shortcut) while it has the keyboard.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (key->modifiers() == Qt::NoModifier &&
        (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter || key->key() == Qt::Key_Space)) {
      event->accept();
      return true;
    }
  }
  return QToolButton::event(event);
}

void ChoiceTileButton::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
    event->accept();
    click();
    return;
  }
  QToolButton::keyPressEvent(event); // Space: pressed and released, a click
}

void ChoiceTileButton::focusInEvent(QFocusEvent* event) {
  QToolButton::focusInEvent(event);
  keyboardstop::focusIn(this, *event);
}

void ChoiceTileButton::focusOutEvent(QFocusEvent* event) {
  keyboardstop::focusOut(this);
  QToolButton::focusOutEvent(event);
}

void ChoiceTileButton::resizeEvent(QResizeEvent* event) {
  QToolButton::resizeEvent(event);
  // The texts wrap to more or fewer lines at the new width: the height the
  // hints say changes with them.
  const int height = heightForWidth(width());
  if (height != m_hintHeight) {
    m_hintHeight = height;
    updateGeometry();
  }
}

void ChoiceTileButton::changeEvent(QEvent* event) {
  QToolButton::changeEvent(event);
  if (event->type() == QEvent::FontChange) {
    followFont();
    updateGeometry();
  }
}

void ChoiceTileButton::followFont() {
  QFont small = font();
  if (small.pointSizeF() > 0.0) {
    small.setPointSizeF(small.pointSizeF() * 0.85);
  } else if (small.pixelSize() > 0) {
    small.setPixelSize(std::max(1, small.pixelSize() * 85 / 100));
  }
  m_detail->setFont(small);
}

} // namespace mitcad
