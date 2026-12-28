// SPDX-License-Identifier: MIT
#include "FeatureNameField.hpp"

#include <algorithm>

#include <QApplication>
#include <QBoxLayout>
#include <QCoreApplication>
#include <QEvent>
#include <QFocusEvent>
#include <QFontMetrics>
#include <QKeyEvent>
#include <QLayoutItem>
#include <QMargins>
#include <QScrollArea>
#include <QScrollBar>
#include <QSizePolicy>
#include <QStyle>
#include <QWidget>

#include "TestSync.hpp"

namespace mitcad {
namespace {

bool isEnter(const QKeyEvent* key) { return key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter; }

// Enter or Esc alone: the keys a field with its own keys takes.
bool endsTyping(const QKeyEvent* key) {
  return (isEnter(key) || key->key() == Qt::Key_Escape) &&
         (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::NoModifier;
}

// Tab or Shift+Tab: the keys that step the keyboard to another widget.
bool stepsFocus(const QKeyEvent* key) {
  return (key->key() == Qt::Key_Tab || key->key() == Qt::Key_Backtab) &&
         (key->modifiers() & ~Qt::KeyboardModifiers(Qt::ShiftModifier | Qt::KeypadModifier)) == Qt::NoModifier;
}

// Hidden by its owner, not only because what it is in is not shown yet.
bool hiddenAway(const QWidget* widget) {
  return widget->isHidden() && widget->testAttribute(Qt::WA_WState_ExplicitShowHide);
}

} // namespace

FeatureNameField::FeatureNameField(Keys keys, QWidget* parent) : QLineEdit(parent), m_keys(keys) {
  // It takes the room its row has and asks for none: the panel stays as
  // wide as it was without it.
  setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
  // Not a stop of Tab, which is also what Qt gives the keyboard to by itself.
  setFocusPolicy(Qt::ClickFocus);
  QCoreApplication::instance()->installEventFilter(this);
  connect(this, &QLineEdit::textEdited, this, &FeatureNameField::nameTyped);
}

void FeatureNameField::showName(const FeatureName& name) {
  if (!name.shown && !name.several) {
    hide();
    return;
  }
  setEnabled(name.shown);
  if (const QString shown = name.shown ? name.text() : QString(); shown != text()) {
    setText(shown);
    if (!hasFocus()) {
      setCursorPosition(0); // a long name from its start
    }
  }
  setPlaceholderText(name.shown ? name.defaultName : tr("Default names"));
  const QString tip = tooltipOf(name);
  setToolTip(tip);
  setAccessibleName(accessibleNameOf(name));
  setAccessibleDescription(tip);
  show();
}

QString FeatureNameField::tooltipOf(const FeatureName& name) {
  if (!name.shown) {
    return tr("No single feature to name: each new one gets its default name");
  }
  // Not known yet: a text of its own, as the place takes only a name.
  if (name.defaultName.isEmpty()) {
    return name.sketch ? tr("The sketch's name in the Browser and on the timeline. Empty: its default name")
                       : tr("The feature's name in the Browser and on the timeline. Empty: its default name");
  }
  return (name.sketch ? tr("The sketch's name in the Browser and on the timeline. Empty: %1")
                      : tr("The feature's name in the Browser and on the timeline. Empty: %1"))
      .arg(name.defaultName);
}

QString FeatureNameField::accessibleNameOf(const FeatureName& name) {
  if (!name.shown) {
    return name.kind;
  }
  const QString now = name.text().trimmed();
  return QStringLiteral("%1 %2").arg(name.kind, now.isEmpty() ? name.defaultName : now).trimmed();
}

int FeatureNameField::widthOf(const QString& text) const {
  // What the style adds around the text, from its own hint for a line edit.
  const QFontMetrics metrics = fontMetrics();
  const int around = std::max(0, QLineEdit::sizeHint().width() - metrics.horizontalAdvance(QLatin1Char('x')) * 17);
  return metrics.horizontalAdvance(text) + around;
}

QSize FeatureNameField::sizeHint() const {
  return {widthOf(QStringLiteral("RectangularPattern")), QLineEdit::sizeHint().height()};
}

QSize FeatureNameField::minimumSizeHint() const {
  return {widthOf(QStringLiteral("Extrude10")), QLineEdit::minimumSizeHint().height()};
}

bool FeatureNameField::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::KeyPress && focusPolicy() == Qt::ClickFocus && isVisible() && isEnabled() &&
      stepsFocus(static_cast<const QKeyEvent*>(event))) {
    // A line edit elsewhere steps by itself (a value editor in the view, on
    // to the panel's next field) and is hidden on the way.
    const auto* edit = qobject_cast<const QLineEdit*>(QApplication::focusWidget());
    if (edit == nullptr || edit == this || (parentWidget() != nullptr && parentWidget()->isAncestorOf(edit))) {
      setFocusPolicy(Qt::StrongFocus);
      TestSync::singleShot(0, this, [this] { setFocusPolicy(Qt::ClickFocus); }); // the press is handled
    }
  }
  return QLineEdit::eventFilter(watched, event);
}

bool FeatureNameField::event(QEvent* event) {
  if (m_keys == Keys::Own && event->type() == QEvent::ShortcutOverride &&
      endsTyping(static_cast<const QKeyEvent*>(event))) {
    event->accept(); // the window's Enter and Esc are not for this field
    return true;
  }
  return QLineEdit::event(event);
}

void FeatureNameField::keyPressEvent(QKeyEvent* event) {
  if (m_keys != Keys::Own || !endsTyping(event)) {
    QLineEdit::keyPressEvent(event);
    return;
  }
  event->accept();
  if (!isEnter(event) && text() != m_before) {
    setText(m_before);
    emit nameTyped(m_before);
  }
  emit left();
}

void FeatureNameField::focusInEvent(QFocusEvent* event) {
  if (event->reason() != Qt::PopupFocusReason && event->reason() != Qt::ActiveWindowFocusReason) {
    m_before = text();
  }
  QLineEdit::focusInEvent(event);
}

void FeatureNameField::focusOutEvent(QFocusEvent* event) {
  QLineEdit::focusOutEvent(event);
  if (event->reason() != Qt::PopupFocusReason && event->reason() != Qt::ActiveWindowFocusReason) {
    setCursorPosition(0);
  }
}

TitleRowField::TitleRowField(QWidget* host, QHBoxLayout* row, QBoxLayout* column, QWidget* title, int titleStretch,
                             QWidget* field, int fieldStretch)
    : QObject(field), m_host(host), m_row(row), m_column(column), m_title(title), m_titleStretch(titleStretch),
      m_stretch(titleStretch), m_field(field), m_fieldStretch(std::max(1, fieldStretch)) {
  m_row->insertWidget(m_row->indexOf(m_title) + 1, m_field, m_fieldStretch);
  host->installEventFilter(this);
  place();
}

int TitleRowField::settledWidth() const {
  const int width = m_host->contentsRect().width();
  for (const QWidget* at = m_host->parentWidget(); at != nullptr; at = at->parentWidget()) {
    const auto* area = qobject_cast<const QScrollArea*>(at);
    if (area == nullptr) {
      continue;
    }
    const QScrollBar* bar = area->verticalScrollBar();
    if (area->widget() == nullptr || !area->widgetResizable() ||
        area->verticalScrollBarPolicy() != Qt::ScrollBarAsNeeded ||
        area->style()->styleHint(QStyle::SH_ScrollBar_Transient, nullptr, bar) != 0) {
      return width; // the bar takes no room, or has it always
    }
    // What the area's widget is wider than the room beside the bar: nothing
    // while the bar is there. Not from the viewport, which gets its new
    // size after the widget when the bar goes.
    const int besideBar = area->maximumViewportSize().width() - bar->sizeHint().width();
    return width - std::max(0, area->widget()->width() - besideBar);
  }
  return width;
}

void TitleRowField::place() {
  if (hiddenAway(m_field)) {
    stretchTitle(m_titleStretch);
    return;
  }
  const int width = settledWidth();
  const QMargins margins = m_host->layout() != nullptr ? m_host->layout()->contentsMargins() : QMargins();
  const int room = width - margins.left() - margins.right();
  // What the row holds without the field, each at the width it asks for; a
  // widget that asks for none (a line cut to its room) shares what is left
  // with the field, each by its stretch.
  int taken = 0;
  int shares = m_fieldStretch;
  for (int i = 0; i < m_row->count(); ++i) {
    const QLayoutItem* item = m_row->itemAt(i);
    const QWidget* widget = item->widget();
    if (widget == nullptr || widget == m_field || hiddenAway(widget)) {
      continue;
    }
    if (widget->sizePolicy().horizontalPolicy() == QSizePolicy::Ignored) {
      shares += m_row->stretch(i);
    } else {
      taken += item->sizeHint().width();
    }
    taken += std::max(0, m_row->spacing());
  }
  const int wanted = (m_field->minimumSizeHint().width() * shares + m_fieldStretch - 1) / m_fieldStretch;
  const bool beside = taken + wanted <= room;
  if (beside != m_beside) {
    m_beside = beside;
    if (beside) {
      m_column->removeWidget(m_field);
      m_row->insertWidget(m_row->indexOf(m_title) + 1, m_field, m_fieldStretch);
    } else {
      m_row->removeWidget(m_field);
      m_column->insertWidget(m_column->indexOf(m_row) + 1, m_field);
    }
  }
  stretchTitle(m_beside ? 0 : m_titleStretch);
}

void TitleRowField::stretchTitle(int stretch) {
  // Only a change: every one asks for a new layout, which comes back here.
  if (stretch != m_stretch) {
    m_stretch = stretch;
    m_row->setStretchFactor(m_title, stretch);
  }
}

bool TitleRowField::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_host) {
    switch (event->type()) {
    case QEvent::Resize:
    case QEvent::Show:
    case QEvent::LayoutRequest:
    case QEvent::FontChange:
    case QEvent::StyleChange:
      place();
      break;
    default:
      break;
    }
  }
  return QObject::eventFilter(watched, event);
}

} // namespace mitcad
