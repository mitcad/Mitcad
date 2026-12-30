// SPDX-License-Identifier: MIT
// Qt's Cocoa plugin answers accessibility clients with one native element
// (QMacAccessibilityElement) per accessible interface, and with placeholder
// elements for a table's rows, columns and unread cells, which carry the
// id of the table itself. In Qt 6.12.0 each of them, when it ends, deletes
// the interface its id names: reading one selected item replaces its
// placeholder, and that deletes the whole list's interface with the
// interfaces of the items still being read. The next one read is freed
// memory (mitcad#7362). Qt 6.12.1 took those deletions out (QTBUG-149612);
// the views and Qt's cache own the interfaces.
//
// The class is the plugin's own and has no public interface, so the methods
// are replaced through the Objective-C runtime, and only where the class
// still has the deletions (its class method removeElementsFromCache:, which
// went with them).
#import <AppKit/AppKit.h>
#import <objc/runtime.h>

#include "../MacAccessibility.hpp"

#include <cstddef>

#include <QAccessible>
#include <QAccessibleInterface>
#include <QDebug>

#include <QtGui/private/qguiapplication_p.h>
#include <QtGui/qpa/qplatformaccessibility.h>
#include <QtGui/qpa/qplatformintegration.h>

namespace mitcad::mac {
namespace {

// The methods take and give the elements as plain pointers: ARC must
// neither retain an element that is ending nor release one being made.
using EndFunction = void (*)(void*, SEL);
using MakeFunction = void* (*)(void*, SEL, QAccessible::Id, void*);
using ParentFunction = void* (*)(void*, SEL);

struct ElementClass {
  std::ptrdiff_t id = 0;     // the interface's id, 0 once invalidated
  std::ptrdiff_t row = 0;    // the place in its table when it was made
  std::ptrdiff_t column = 0;
  std::ptrdiff_t role = 0;   // a placeholder's role; nil for an interface's own element
  EndFunction end = nullptr;
  MakeFunction make = nullptr;
  ParentFunction parent = nullptr;
};
ElementClass g_element;
QAccessible::UpdateHandler g_nextUpdate = nullptr;

template <typename T>
T& field(void* element, std::ptrdiff_t offset) {
  return *reinterpret_cast<T*>(static_cast<char*>(element) + offset);
}

bool fieldOffset(Class element, const char* name, std::ptrdiff_t& offset) {
  Ivar variable = class_getInstanceVariable(element, name);
  if (variable == nullptr) {
    return false;
  }
  offset = ivar_getOffset(variable);
  return true;
}

QAccessibleTableCellInterface* cellOf(QAccessible::Id id) {
  QAccessibleInterface* item = QAccessible::accessibleInterface(id);
  return item != nullptr ? item->tableCellInterface() : nullptr;
}

// +removeElementsFromCache: deleted the interfaces of rows and cells.
void keepInterfaces(void*, SEL, void*) {}

// -dealloc deleted the interface of the id the element still had.
void endElement(void* self, SEL command) {
  field<QAccessible::Id>(self, g_element.id) = 0;
  g_element.end(self, command);
}

// -initWithId:role: puts a cell's element into its table's row; an item
// that is not laid out (below a collapsed row) has none, and row -1 raised
// an exception. Made as a placeholder, which is put nowhere, then given
// its own interface's role.
void* makeElement(void* self, SEL command, QAccessible::Id id, void* role) {
  const QAccessibleTableCellInterface* cell = role == nullptr ? cellOf(id) : nullptr;
  if (cell == nullptr || (cell->rowIndex() >= 0 && cell->columnIndex() >= 0)) {
    return g_element.make(self, command, id, role);
  }
  void* made = g_element.make(self, command, id, (__bridge void*)NSAccessibilityCellRole);
  if (made != nullptr) {
    field<void*>(made, g_element.role) = nullptr;
  }
  return made;
}

// -accessibilityParent looked up a cell's row by the place it had when its
// element was made. The place it has now; a row that is gone is no parent.
void* parentOfElement(void* self, SEL command) {
  if (field<void*>(self, g_element.role) == nullptr) {
    if (const QAccessibleTableCellInterface* cell = cellOf(field<QAccessible::Id>(self, g_element.id))) {
      field<int>(self, g_element.row) = cell->rowIndex();
      field<int>(self, g_element.column) = cell->columnIndex();
    }
  }
  @try {
    return g_element.parent(self, command);
  } @catch (NSException* exception) {
    if (![exception.name isEqualToString:NSRangeException]) {
      @throw;
    }
    return nullptr;
  }
}

// Qt announces an interface that is about to go, and the plugin only makes
// a native element for it, in the middle of the cache's removal
// (QTBUG-149629). The removal itself tells the clients that hold one.
void passUpdate(QAccessibleEvent* event) {
  if (event->type() == QAccessible::ObjectDestroyed) {
    return;
  }
  if (g_nextUpdate != nullptr) {
    g_nextUpdate(event);
    return;
  }
  QPlatformIntegration* platform = QGuiApplicationPrivate::platformIntegration();
  if (QPlatformAccessibility* accessibility = platform != nullptr ? platform->accessibility() : nullptr) {
    accessibility->notifyAccessibilityUpdate(event);
  }
}

} // namespace

void guardAccessibilityElements() {
  static bool guarded = false;
  // Nil on another platform plugin (offscreen).
  Class element = NSClassFromString(@"QMacAccessibilityElement");
  if (guarded || element == nil) {
    return;
  }
  Method end = class_getInstanceMethod(element, sel_registerName("dealloc"));
  Method make = class_getInstanceMethod(element, sel_registerName("initWithId:role:"));
  Method parent = class_getInstanceMethod(element, sel_registerName("accessibilityParent"));
  if (end == nullptr || make == nullptr || parent == nullptr || !fieldOffset(element, "axid", g_element.id) ||
      !fieldOffset(element, "m_rowIndex", g_element.row) || !fieldOffset(element, "m_columnIndex", g_element.column) ||
      !fieldOffset(element, "synthesizedRole", g_element.role)) {
    qWarning().noquote() << QStringLiteral("Accessibility elements not guarded: Qt %1 has others")
                                .arg(QLatin1String(qVersion()));
    return;
  }
  guarded = true;
  g_element.make = reinterpret_cast<MakeFunction>(method_getImplementation(make));
  method_setImplementation(make, reinterpret_cast<IMP>(&makeElement));
  g_element.parent = reinterpret_cast<ParentFunction>(method_getImplementation(parent));
  method_setImplementation(parent, reinterpret_cast<IMP>(&parentOfElement));
  Method remove = class_getClassMethod(element, sel_registerName("removeElementsFromCache:"));
  if (remove != nullptr) {
    method_setImplementation(remove, reinterpret_cast<IMP>(&keepInterfaces));
    g_element.end = reinterpret_cast<EndFunction>(method_getImplementation(end));
    method_setImplementation(end, reinterpret_cast<IMP>(&endElement));
  }
  g_nextUpdate = QAccessible::installUpdateHandler(&passUpdate);
  qDebug().noquote() << QStringLiteral("Accessibility elements guarded: Qt %1, %2")
                            .arg(QLatin1String(qVersion()), remove != nullptr ? QStringLiteral("deletions taken out")
                                                                              : QStringLiteral("no deletions"));
}

} // namespace mitcad::mac
