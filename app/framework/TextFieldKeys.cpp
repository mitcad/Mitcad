// SPDX-License-Identifier: MIT
#include "TextFieldKeys.hpp"

#include <QChar>
#include <QCoreApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QWidget>
#include <QtLogging>

#include "PreviewHold.hpp"

namespace mitcad {
namespace {

// Text a field would insert: Ctrl+E gives a control character, an arrow key
// on macOS a private one.
bool printable(const QString& text) {
  if (text.isEmpty()) {
    return false;
  }
  for (const QChar c : text) {
    if (!c.isPrint() && !c.isSurrogate()) {
      return false;
    }
  }
  return true;
}

} // namespace

TypingPlatform currentTypingPlatform() {
#if defined(Q_OS_WIN)
  return TypingPlatform::Windows;
#elif defined(Q_OS_MACOS)
  return TypingPlatform::MacOS;
#else
  return TypingPlatform::Other;
#endif
}

bool typesWithAltGr(Qt::KeyboardModifiers modifiers, const QString& text, TypingPlatform platform) {
  if (!printable(text) || modifiers.testFlag(Qt::MetaModifier)) {
    return false;
  }
  const bool control = modifiers.testFlag(Qt::ControlModifier);
  const bool alt = modifiers.testFlag(Qt::AltModifier);
  if (modifiers.testFlag(Qt::GroupSwitchModifier)) {
    return !control && !alt;
  }
  switch (platform) {
  case TypingPlatform::Windows:
    return control && alt;
  case TypingPlatform::MacOS:
    return alt && !control;
  case TypingPlatform::Other:
    break;
  }
  return false;
}

TextFieldKeys::TextFieldKeys(TypingPlatform platform, QObject* parent) : QObject(parent), m_platform(platform) {}

bool TextFieldKeys::handle(QObject* watched, QEvent* event) const {
  if (event->type() != QEvent::ShortcutOverride) {
    return false;
  }
  const auto* widget = qobject_cast<const QWidget*>(watched);
  if (!PreviewHold::editsText(widget)) {
    return false;
  }
  const auto* key = static_cast<const QKeyEvent*>(event);
  if (!typesWithAltGr(key->modifiers(), key->text(), m_platform)) {
    return false;
  }
  if (!key->isAutoRepeat()) {
    qDebug().noquote() << QStringLiteral("Text field keeps a character typed with AltGr: %1")
                              .arg(widget->objectName().isEmpty()
                                       ? QString::fromLatin1(widget->metaObject()->className())
                                       : widget->objectName());
  }
  event->accept();
  return true;
}

bool TextFieldKeys::eventFilter(QObject* watched, QEvent* event) {
  return handle(watched, event) || QObject::eventFilter(watched, event);
}

void installTextFieldKeys() {
  if (auto* application = QCoreApplication::instance()) {
    application->installEventFilter(new TextFieldKeys(currentTypingPlatform(), application));
  }
}

} // namespace mitcad
