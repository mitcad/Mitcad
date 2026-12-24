// SPDX-License-Identifier: MIT
// The system's own keyboard layouts typed by the UI tests on macOS
// (mitcad#5001, platform/KeyboardLayoutInput.hpp): the key's place is the
// key code at which the system's US layout types the letter, the layout's
// characters there come from its own layout data (UCKeyTranslate), and the
// key is sent as key-down and key-up NSEvents with that key code and those
// characters, which Qt's Cocoa plugin turns into key events as from a
// person's keyboard. No input source is selected: the user's layout stays.
#include "../KeyboardLayoutInput.hpp"

#include <QChar>
#include <QWindow>

#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

namespace mitcad::layout_input {
namespace {

// The input sources of a layout, in the order tried: the first one the
// system has is read.
NSArray<NSString*>* sourceIds(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return @[ @"com.apple.keylayout.US" ];
  }
  if (layout == QLatin1String("ru")) {
    return @[ @"com.apple.keylayout.Russian", @"com.apple.keylayout.Russian-PC" ];
  }
  if (layout == QLatin1String("ua")) {
    return @[ @"com.apple.keylayout.Ukrainian-PC", @"com.apple.keylayout.Ukrainian" ];
  }
  if (layout == QLatin1String("de")) {
    return @[ @"com.apple.keylayout.German" ];
  }
  return nil;
}

QString layoutWords(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return QStringLiteral("US English");
  }
  if (layout == QLatin1String("ru")) {
    return QStringLiteral("Russian");
  }
  if (layout == QLatin1String("de")) {
    return QStringLiteral("German");
  }
  return QStringLiteral("Ukrainian");
}

// The layout's key data (kTISPropertyUnicodeKeyLayoutData), copied; nil
// when the system has none of its input sources installed.
NSData* layoutData(const QString& layout, QString& error) {
  NSArray<NSString*>* ids = sourceIds(layout);
  if (ids == nil) {
    error = QStringLiteral("'%1' is no keyboard layout the test knows").arg(layout);
    return nil;
  }
  for (NSString* sourceId in ids) {
    NSDictionary* properties = @{(__bridge NSString*)kTISPropertyInputSourceID : sourceId};
    CFArrayRef list = TISCreateInputSourceList((__bridge CFDictionaryRef)properties, true);
    if (list == nullptr) {
      continue;
    }
    NSData* copy = nil;
    if (CFArrayGetCount(list) > 0) {
      auto source = static_cast<TISInputSourceRef>(const_cast<void*>(CFArrayGetValueAtIndex(list, 0)));
      auto data = static_cast<CFDataRef>(TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData));
      if (data != nullptr) {
        copy = [(__bridge NSData*)data copy];
      }
    }
    CFRelease(list);
    if (copy != nil) {
      return copy;
    }
  }
  error = QStringLiteral("the %1 keyboard layout is not on this system").arg(layoutWords(layout));
  return nil;
}

// UCKeyTranslate's modifier state of Option, macOS's AltGr.
constexpr UInt32 kOptionState = (optionKey >> 8) & 0xFF;

// What the layout types at a key code with a modifier state (0: without
// modifiers); empty for none.
QString translate(NSData* data, UInt16 keyCode, UInt32 modifierState = 0) {
  const auto* layout = static_cast<const UCKeyboardLayout*>(data.bytes);
  UInt32 deadKeyState = 0;
  UniChar characters[8] = {};
  UniCharCount length = 0;
  const OSStatus status = UCKeyTranslate(layout, keyCode, kUCKeyActionDown, modifierState, LMGetKbdType(),
                                         kUCKeyTranslateNoDeadKeysMask, &deadKeyState, 8, &length, characters);
  if (status != noErr || length == 0) {
    return {};
  }
  return QString::fromUtf16(reinterpret_cast<const char16_t*>(characters), static_cast<qsizetype>(length));
}

bool latinKey(int key) { return (key >= Qt::Key_A && key <= Qt::Key_Z) || (key >= Qt::Key_0 && key <= Qt::Key_9); }

// The key code at which the US layout types `key` (its lower case): the
// main keys come before the keypad's (kVK_ANSI_Keypad1 and on), so a
// digit is the digit row's.
bool placeOf(int key, UInt16& keyCode, QString& error) {
  NSData* us = layoutData(QStringLiteral("us"), error);
  if (us == nil) {
    return false;
  }
  const QString wanted = QChar(static_cast<char16_t>(key)).toLower();
  for (UInt16 code = 0; code < 128; ++code) {
    if (translate(us, code) == wanted) {
      keyCode = code;
      return true;
    }
  }
  error = QStringLiteral("the US English keyboard layout has no place for the key");
  return false;
}

NSEvent* keyEvent(NSEventType type, NSWindow* window, NSString* characters, NSString* plainCharacters,
                  NSEventModifierFlags flags, UInt16 keyCode) {
  return [NSEvent keyEventWithType:type
                          location:NSZeroPoint
                     modifierFlags:flags
                         timestamp:[NSProcessInfo processInfo].systemUptime
                      windowNumber:window.windowNumber
                           context:nil
                        characters:characters
       charactersIgnoringModifiers:plainCharacters
                         isARepeat:NO
                           keyCode:keyCode];
}

} // namespace

bool knownLayout(const QString& layout) { return sourceIds(layout) != nil; }

bool layoutKeyAt(const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  typed = LayoutKey();
  if (!latinKey(key)) {
    error = QStringLiteral("the key is no Latin letter or digit");
    return false;
  }
  UInt16 keyCode = 0;
  if (!placeOf(key, keyCode, error)) {
    return false;
  }
  NSData* data = layoutData(layout, error);
  if (data == nil) {
    return false;
  }
  typed.text = translate(data, keyCode);
  if (typed.text.isEmpty()) {
    error = QStringLiteral("the %1 keyboard layout types no letter at that place").arg(layoutWords(layout));
    return false;
  }
  typed.key = static_cast<int>(typed.text.at(0).toUpper().unicode());
  typed.nativeScanCode = 0;
  typed.nativeVirtualKey = keyCode;
  if (altGr) {
    typed.text = translate(data, keyCode, kOptionState);
    typed.modifiers = Qt::AltModifier;
    if (typed.text.isEmpty()) {
      error = QStringLiteral("the %1 keyboard layout types no character with Option at that place")
                  .arg(layoutWords(layout));
      return false;
    }
  }
  return true;
}

bool postsNativeKeys() { return true; }

bool postKey(QWindow* window, const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  if (!layoutKeyAt(layout, key, typed, error, altGr)) {
    return false;
  }
  if (window == nullptr) {
    error = QStringLiteral("no window takes the keys");
    return false;
  }
  NSView* view = (__bridge NSView*)reinterpret_cast<void*>(window->winId());
  NSWindow* nsWindow = view.window;
  if (nsWindow == nil) {
    error = QStringLiteral("the window that takes the keys has no native window");
    return false;
  }
  NSString* characters = typed.text.toNSString();
  const auto keyCode = static_cast<UInt16>(typed.nativeVirtualKey);
  // The characters without modifiers: the key's own letter.
  NSString* plainCharacters =
      altGr ? QString(QChar(static_cast<char16_t>(typed.key))).toLower().toNSString() : characters;
  const NSEventModifierFlags flags = altGr ? NSEventModifierFlagOption : 0;
  NSEvent* down = keyEvent(NSEventTypeKeyDown, nsWindow, characters, plainCharacters, flags, keyCode);
  NSEvent* up = keyEvent(NSEventTypeKeyUp, nsWindow, characters, plainCharacters, flags, keyCode);
  if (down == nil || up == nil) {
    error = QStringLiteral("the key's events could not be made");
    return false;
  }
  if (NSApp.isActive && nsWindow.isKeyWindow) {
    // Through the application's queue, as a keyboard's keys come (the menu
    // bar's key equivalents first).
    [NSApp postEvent:down atStart:NO];
    [NSApp postEvent:up atStart:NO];
  } else {
    // An inactive application's queue gives keys to no window: straight to
    // the window's first responder (Qt's view).
    [nsWindow sendEvent:down];
    [nsWindow sendEvent:up];
  }
  return true;
}

void endKeys(QWindow*) {}

} // namespace mitcad::layout_input
