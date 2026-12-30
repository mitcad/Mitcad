// SPDX-License-Identifier: MIT
// The window read through its native accessibility elements for the UI
// tests (mitcad#7362): the methods AppKit calls for another program's
// request, called in this process.
#import <AppKit/AppKit.h>
#import <objc/message.h>

#include "../MacAccessibility.hpp"

#include <cstddef>
#include <utility>
#include <vector>

#include <QAbstractItemView>
#include <QAccessible>
#include <QAccessibleInterface>
#include <QApplication>
#include <QPointer>
#include <QStringList>
#include <QWidget>

namespace mitcad::mac {
namespace {

// A walk stops here: no window of the tests is near it.
constexpr NSUInteger kElementLimit = 20000;
constexpr int kDepthLimit = 64;

// Qt's native element of an interface, as its view finds the window's.
id<NSAccessibility> elementOf(QAccessibleInterface* item) {
  Class element = NSClassFromString(@"QMacAccessibilityElement");
  if (element == nil || item == nullptr) {
    return nil;
  }
  using Lookup = id (*)(Class, SEL, QAccessible::Id);
  return reinterpret_cast<Lookup>(objc_msgSend)(element, sel_registerName("elementWithId:"),
                                                QAccessible::uniqueId(item));
}

// What a client asks of each element in one request; the sum only keeps
// the reads.
NSUInteger readAttributes(id<NSAccessibility> element) {
  NSUInteger read = [element accessibilityRole].length + [element accessibilityTitle].length;
  read += [element accessibilityValue] != nil ? 1 : 0;
  read += [element accessibilityParent] != nil ? 1 : 0;
  read += [element accessibilitySelectedChildren].count;
  read += NSIsEmptyRect([element accessibilityFrame]) ? 0 : 1;
  return read;
}

void walk(id<NSAccessibility> element, int depth, NSMutableArray* found) {
  if (element == nil || depth > kDepthLimit || found.count >= kElementLimit) {
    return;
  }
  [found addObject:element];
  readAttributes(element);
  for (id child in [element accessibilityChildren]) {
    walk(child, depth + 1, found);
  }
}

// The names of a view's selected items that clients are given: Qt's native
// layer leaves out those not in sight.
QStringList selectedNames(QAccessibleInterface* view) {
  QStringList names;
  const QList<QAccessibleInterface*> items = view->selectionInterface()->selectedItems();
  for (QAccessibleInterface* item : items) {
    if (item == nullptr || !item->isValid()) {
      continue;
    }
    const QAccessible::State state = item->state();
    if (!state.invisible && !state.offscreen && !state.invalid) {
      names << item->text(QAccessible::Name);
    }
  }
  return names;
}

QString nameOf(const QWidget* view) {
  return QStringLiteral("%1 '%2'").arg(QLatin1String(view->metaObject()->className()), view->objectName());
}

using KnownView = std::pair<QPointer<QAbstractItemView>, QAccessible::Id>;

// A view that is still there and whose interface is not.
QString lostInterface(const std::vector<KnownView>& views, const QString& when) {
  for (const auto& [view, id] : views) {
    if (!view.isNull() && QAccessible::accessibleInterface(id) == nullptr) {
      return QStringLiteral("the accessible interface of %1 was deleted %2").arg(nameOf(view), when);
    }
  }
  return QString();
}

} // namespace

NativeAccessibilityRead readNativeAccessibility() {
  static std::vector<KnownView> known;
  static NSMutableArray* held = nil;
  NativeAccessibilityRead read;
  read.fault = lostInterface(known, QStringLiteral("since the read before"));
  if (!read.fault.isEmpty()) {
    return read;
  }
  known.clear();
  NSMutableArray* found = [NSMutableArray array];
  @autoreleasepool {
    const QWidgetList windows = QApplication::topLevelWidgets();
    for (QWidget* window : windows) {
      if (!window->isVisible() || window->windowHandle() == nullptr) {
        continue;
      }
      // The view's own answer to a client: it turns Qt's accessibility on.
      NSView* native = (__bridge NSView*)reinterpret_cast<void*>(window->winId());
      [native accessibilityFocusedUIElement];
      // The selections first: a selected item no client has read yet is
      // the case that deleted its view's interface.
      const QList<QAbstractItemView*> views = window->findChildren<QAbstractItemView*>();
      for (QAbstractItemView* view : views) {
        QAccessibleInterface* item = view->isVisible() ? QAccessible::queryAccessibleInterface(view) : nullptr;
        if (item == nullptr || item->selectionInterface() == nullptr) {
          continue;
        }
        ++read.views;
        known.emplace_back(view, QAccessible::uniqueId(item));
        const QStringList wanted = selectedNames(item);
        QStringList names;
        for (id<NSAccessibility> selected in [elementOf(item) accessibilitySelectedChildren]) {
          names << QString::fromNSString([selected accessibilityTitle]);
        }
        read.selected += static_cast<int>(names.size());
        if (names != wanted) {
          read.fault = QStringLiteral("%1 answers the selected items '%2', not '%3'")
                           .arg(nameOf(view), names.join(QStringLiteral("', '")), wanted.join(QStringLiteral("', '")));
          return read;
        }
        read.fault = lostInterface(known, QStringLiteral("by reading its selected items"));
        if (!read.fault.isEmpty()) {
          return read;
        }
      }
      walk(elementOf(QAccessible::queryAccessibleInterface(window)), 0, found);
    }
    for (id<NSAccessibility> element in held) {
      ++read.earlier;
      readAttributes(element);
      [element accessibilityChildren];
      if ([[element accessibilityRole] isEqualToString:NSAccessibilityUnknownRole]) {
        ++read.obsolete;
      }
    }
    read.elements = static_cast<int>(found.count);
    held = found;
  }
  // The elements the read replaced have ended with the pool.
  read.fault = lostInterface(known, QStringLiteral("by the read"));
  if (read.fault.isEmpty() && read.elements == 0) {
    read.fault = QStringLiteral("no window answered");
  }
  return read;
}

} // namespace mitcad::mac
