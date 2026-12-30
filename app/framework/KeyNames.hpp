// SPDX-License-Identifier: MIT
#pragma once

#include <QChar>
#include <QKeyCombination>
#include <QKeySequence>
#include <QLatin1Char>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad {

// Keys in a text a person reads, as the system names them (docs/ui/words.md,
// "Values and keys"; mitcad#7257): "Home", "Ctrl+Shift+F", on macOS the
// keys' signs. The main Enter key is "Enter" on Windows and Linux
// (enterKeyTranslator, Language.hpp). A command's own key comes from its
// registry instead (CommandRegistry::shortcutHint, CommandKeyTexts.hpp).
inline QString nativeKeyText(const QKeySequence& keys) {
  const QString text = keys.toString(QKeySequence::NativeText);
#ifdef Q_OS_MACOS
  // Keep the plain Return sign used in command button hints when Qt uses
  // the alternate hooked arrow. Other shortcuts keep their native text.
  if (keys.count() == 1 && keys[0] == QKeyCombination(Qt::Key_Return) && text == QChar(0x21B5)) {
    return QString(QChar(0x21A9));
  }
#endif
  return text;
}
inline QString nativeKeyText(Qt::Key key) { return nativeKeyText(QKeySequence(key)); }

// The names of several keys that do the same, in their order, each name
// once: the main Enter key and the keypad's are both "Enter" on Windows and
// Linux; on macOS each has its own sign.
inline QStringList nativeKeyTexts(const QList<QKeySequence>& keys) {
  QStringList names;
  for (const QKeySequence& key : keys) {
    const QString name = nativeKeyText(key);
    if (!names.contains(name)) {
      names.append(name);
    }
  }
  return names;
}

// The modifiers held with a click or a drag, for which QKeySequence has no
// text of their own: "Shift", "Ctrl+Shift"; on macOS "⇧", "⇧⌘" (Qt's Ctrl
// is Command there). A text joins it to the click: "%1+click places".
inline QString nativeModifierText(Qt::KeyboardModifiers modifiers) {
  QString text = nativeKeyText(QKeySequence(QKeyCombination(modifiers, Qt::Key_A)));
  text.chop(1); // the A
  if (text.endsWith(QLatin1Char('+'))) {
    text.chop(1);
  }
  return text;
}

} // namespace mitcad
