// SPDX-License-Identifier: MIT
#include "platform/MacChrome.hpp"
#include "platform/MacTestApplication.hpp"

#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include "platform/NativeDialogs.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeMacWindow.hpp"
#endif
#include <QPointer>

#import <CoreGraphics/CoreGraphics.h>
#include <dlfcn.h>
#include <unistd.h>

#include <algorithm>
#include <cstdint>
#include <functional>
#include <vector>

#include <QCoreApplication>
#include <QAction>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFileInfo>
#include <QGuiApplication>
#include <QHash>
#include <QIconEngine>
#include <QImage>
#include <QList>
#include <QMenu>
#include <QMenuBar>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QRectF>
#include <QRegularExpression>
#include <QSize>
#include <QStringList>
#include <QVariant>
#include <QWidget>

#ifdef MITCAD_MAC_UI
@interface MITCADDocumentVisibilityObserver : NSObject {
@public
  QPointer<QWidget> presenter;
  std::function<void(bool)> visible;
}
- (void)occlusionChanged:(NSNotification*)notification;
@end
@implementation MITCADDocumentVisibilityObserver
- (void)occlusionChanged:(NSNotification*)notification {
  NSWindow* window = notification.object;
  if (presenter && visible) visible((window.occlusionState & NSWindowOcclusionStateVisible) != 0);
}
- (void)dealloc { [NSNotificationCenter.defaultCenter removeObserver:self]; }
@end
#endif // MITCAD_MAC_UI

namespace mitcad::mac {
#ifdef MITCAD_MAC_UI
namespace {

NSView* viewOf(QWidget* widget) {
  // Offscreen Qt window ids are opaque integers, not Cocoa objects.
  if (!widget || QGuiApplication::platformName() != QStringLiteral("cocoa")) return nil;
  return (__bridge NSView*)reinterpret_cast<void*>(widget->winId());
}

// The glass effect view of a card window, if it has one.
NSView* glassViewOf(NSView* qtView) {
  if (@available(macOS 26.0, *)) {
    for (NSView* sibling in qtView.superview.subviews) {
      if ([sibling isKindOfClass:[NSGlassEffectView class]]) {
        return sibling;
      }
    }
  }
  return nil;
}

// An icon of one SF Symbol, rendered by AppKit when it is asked for and tinted
// with the palette's colour of the moment: the symbol is a template image, so
// only its shape counts.
class SymbolIconEngine : public QIconEngine {
public:
  explicit SymbolIconEngine(QString symbol) : m_symbol(std::move(symbol)) {}

  QIconEngine* clone() const override { return new SymbolIconEngine(m_symbol); }

  QString key() const override { return QStringLiteral("mitcad-symbol"); }

  // Any size; the sizes are listed so that the icon is not taken for empty.
  QList<QSize> availableSizes(QIcon::Mode, QIcon::State) override {
    return {QSize(16, 16), QSize(24, 24), QSize(32, 32), QSize(48, 48), QSize(64, 64)};
  }

  QSize actualSize(const QSize& size, QIcon::Mode, QIcon::State) override { return size; }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    return scaledPixmap(size, mode, state, 1.0);
  }

  QPixmap scaledPixmap(const QSize& size, QIcon::Mode mode, QIcon::State, qreal scale) override {
    const QSize device(qRound(size.width() * scale), qRound(size.height() * scale));
    if (device.isEmpty()) {
      return QPixmap();
    }
    const QPalette palette = QGuiApplication::palette();
    QColor color = palette.color(QPalette::Active, QPalette::ButtonText);
    if (mode == QIcon::Disabled) {
      color = palette.color(QPalette::Disabled, QPalette::ButtonText);
    } else if (mode == QIcon::Selected) {
      color = palette.color(QPalette::Active, QPalette::HighlightedText);
    }
    const QString key = QStringLiteral("%1x%2:%3:%4")
                            .arg(device.width())
                            .arg(device.height())
                            .arg(scale)
                            .arg(color.rgba(), 0, 16);
    const auto cached = m_cache.constFind(key);
    if (cached != m_cache.cend()) {
      return cached.value();
    }

    QImage image = render(device);
    if (image.isNull()) {
      return QPixmap();
    }
    {
      // Keeps the symbol's shape (its alpha) and takes the colour.
      QPainter painter(&image);
      painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
      painter.fillRect(image.rect(), color);
    }
    QPixmap pixmap = QPixmap::fromImage(image);
    pixmap.setDevicePixelRatio(scale);
    if (m_cache.size() > 32) {
      m_cache.clear();
    }
    m_cache.insert(key, pixmap);
    return pixmap;
  }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    const qreal ratio = painter->device() != nullptr ? painter->device()->devicePixelRatioF() : 1.0;
    painter->drawPixmap(rect, scaledPixmap(rect.size(), mode, state, ratio));
  }

private:
  // The symbol, in black, fitted and centred in an image of `device` pixels.
  QImage render(const QSize& device) const {
    NSImage* symbol = [NSImage imageWithSystemSymbolName:m_symbol.toNSString() accessibilityDescription:nil];
    if (symbol == nil) {
      return QImage();
    }
    QImage image(device, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef context = CGBitmapContextCreate(
        image.bits(), size_t(device.width()), size_t(device.height()), 8, size_t(image.bytesPerLine()), space,
        kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Host);
    CGColorSpaceRelease(space);
    if (context == nullptr) {
      return QImage();
    }
    // Flipped, so that the image's top row is the top of the drawing.
    NSGraphicsContext* graphics = [NSGraphicsContext graphicsContextWithCGContext:context flipped:YES];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = graphics;
    CGContextTranslateCTM(context, 0, device.height());
    CGContextScaleCTM(context, 1, -1);

    const NSSize natural = symbol.size;
    const double fit = natural.width > 0 && natural.height > 0
                           ? qMin(device.width() / natural.width, device.height() / natural.height)
                           : 1.0;
    const NSSize drawn = NSMakeSize(natural.width * fit, natural.height * fit);
    const NSRect target = NSMakeRect((device.width() - drawn.width) / 2, (device.height() - drawn.height) / 2,
                                     drawn.width, drawn.height);
    [symbol drawInRect:target
              fromRect:NSZeroRect
             operation:NSCompositingOperationSourceOver
              fraction:1.0
        respectFlipped:YES
                 hints:nil];
    [NSGraphicsContext restoreGraphicsState];
    CGContextRelease(context);
    return image;
  }

  QString m_symbol;
  QHash<QString, QPixmap> m_cache;
};

void applyImageVisibility(NSMenu* menu) {
  if (@available(macOS 27.0, *)) {
    for (NSMenuItem* item in menu.itemArray) {
      item.preferredImageVisibility = NSMenuItemImageVisibilityVisible;
      if (item.submenu != nil) {
        applyImageVisibility(item.submenu);
      }
    }
  }
}

void applyImageHiding(NSMenu* menu) {
  for (NSMenuItem* item in menu.itemArray) {
    if (@available(macOS 27.0, *)) {
      item.preferredImageVisibility = NSMenuItemImageVisibilityHidden;
    }
    item.image = nil;
    if (item.submenu != nil) {
      applyImageHiding(item.submenu);
    }
  }
}

} // namespace
#endif // MITCAD_MAC_UI

bool headlessTestApplicationIsolated(QString& error) {
  if (NSApp == nil || NSApp.activationPolicy != NSApplicationActivationPolicyProhibited || NSApp.active) {
    error = QStringLiteral("headless macOS application must prohibit activation and remain inactive (policy=%1 active=%2)")
        .arg(NSApp != nil ? int(NSApp.activationPolicy) : -1).arg(bool(NSApp.active));
    return false;
  }
  for (NSWindow* window in NSApp.windows) {
    if (window.visible) {
      error = QStringLiteral("headless macOS application presented a native window");
      return false;
    }
  }
  qInfo("Headless macOS application verified: activation prohibited, inactive, no visible native windows");
  return true;
}

bool prepareHeadlessTestApplication(QString& error) {
  // A bundled executable otherwise has the Regular policy even with Qt's
  // offscreen platform. Accessory is not enough: it can still activate.
  NSApplication* application = NSApplication.sharedApplication;
  if ([application activationPolicy] != NSApplicationActivationPolicyProhibited &&
      ![application setActivationPolicy:NSApplicationActivationPolicyProhibited]) {
    error = QStringLiteral("could not prohibit activation for the headless macOS application");
    return false;
  }
  return headlessTestApplicationIsolated(error);
}

bool systemMenuItemMatches(const QString& title, const QString& keyEquivalent, QString& error) {
  const QRegularExpression pattern(title);
  if (!pattern.isValid()) {
    error = QStringLiteral("not a regular expression: %1").arg(title);
    return false;
  }
  QStringList seen;
  std::function<bool(NSMenu*)> search = [&](NSMenu* menu) -> bool {
    for (NSMenuItem* item in menu.itemArray) {
      const QString text = QString::fromNSString(item.title);
      if (pattern.match(text).hasMatch()) {
        const QString key = QString::fromNSString(item.keyEquivalent);
        seen.append(QStringLiteral("%1 [%2]").arg(text, key));
        if (key == keyEquivalent) return true;
      }
      if (item.submenu != nil && search(item.submenu)) return true;
    }
    return false;
  };
  const bool found = NSApp.mainMenu != nil && search(NSApp.mainMenu);
  error = seen.isEmpty() ? QStringLiteral("no menu item's title matched")
                         : QStringLiteral("matching items [key equivalent]: %1").arg(seen.join(QStringLiteral(", ")));
  return found;
}

bool systemMenuBarMatches(QMenuBar& bar, const QStringList& expected, QString& error) {
  if (!NSApp.isActive || !NSApp.keyWindow) {
    error = QStringLiteral("the application has no active native window");
    return false;
  }
  NSMenu* menu = NSApp.mainMenu;
  NSMenuItem* applicationMenu = menu.itemArray.firstObject;
  QStringList titles;
  for (NSMenuItem* item in menu.itemArray) {
    // A detached Qt menu can leave its title in AppKit with no submenu.
    if (!item.hidden && item.submenu.numberOfItems > 0) titles.append(QString::fromNSString(item.title));
  }
  error = QStringLiteral("usable menus: [%1]").arg(titles.join(QStringLiteral(", ")));
  if (!bar.isNativeMenuBar() || menu == nil || menu != bar.toNSMenu() ||
      applicationMenu.hidden || applicationMenu.submenu.numberOfItems == 0) return false;
  titles.removeFirst();
  if (titles != expected) return false;

  QStringList applicationTitles;
  bool about = false;
  bool settings = false;
  bool quit = false;
  for (NSMenuItem* item in applicationMenu.submenu.itemArray) {
    if (item.hidden || item.separatorItem) continue;
    applicationTitles.append(QString::fromNSString(item.title));
    about = about || [item.title isEqualToString:@"About MitCad"];
    if (!(item.keyEquivalentModifierMask & NSEventModifierFlagCommand)) continue;
    settings = settings || [item.keyEquivalent isEqualToString:@","];
    quit = quit || [item.keyEquivalent isEqualToString:@"q"];
  }
  error = QStringLiteral("application menu: [%1]").arg(applicationTitles.join(QStringLiteral(", ")));
  return about && settings && quit;
}

namespace {

// The answer answerSavePanel armed last (one at a time).
NSTimer* savePanelAnswer = nil;

// The save panel shown now: the modal one, else a visible one (a sheet).
NSSavePanel* shownSavePanel() {
  const auto isSavePanel = [](NSWindow* window) {
    return [window isKindOfClass:[NSSavePanel class]] && ![window isKindOfClass:[NSOpenPanel class]];
  };
  NSWindow* modal = NSApp.modalWindow;
  if (modal != nil && isSavePanel(modal)) return (NSSavePanel*)modal;
  for (NSWindow* window in NSApp.windows) {
    if (window.visible && isSavePanel(window)) return (NSSavePanel*)window;
  }
  return nil;
}

// A folder as the panel holds it, its links resolved (/var is
// /private/var).
QString resolvedFolder(NSURL* url) {
  return url == nil ? QString() : QDir::cleanPath(QString::fromNSString(url.URLByResolvingSymlinksInPath.path));
}

// A modal session stopped from a timer ends only at its next event
// (NSApplication's stopModal): an event of no meaning wakes its loop.
void wakeModalLoop() {
  NSEvent* wake = [NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                     location:NSZeroPoint
                                modifierFlags:0
                                    timestamp:0
                                 windowNumber:0
                                      context:nil
                                      subtype:0
                                        data1:0
                                        data2:0];
  [NSApp postEvent:wake atStart:NO];
}

// The texts and buttons of a window, for the log: what an alert over the
// panel says.
void appendTexts(NSView* view, QStringList& texts) {
  if (view == nil || view.hidden) return;
  if ([view isKindOfClass:[NSButton class]]) {
    texts.append(QStringLiteral("[%1]").arg(QString::fromNSString(((NSButton*)view).title)));
  } else if ([view isKindOfClass:[NSTextField class]]) {
    texts.append(QString::fromNSString(((NSTextField*)view).stringValue));
  }
  for (NSView* child in view.subviews) appendTexts(child, texts);
}

} // namespace

void answerSavePanel(const QString& path, int seconds) {
  // Invalidated only: a timer is not released while its block may run.
  [savePanelAnswer invalidate];
  const QFileInfo target(path);
  NSURL* folder = [NSURL fileURLWithPath:target.absolutePath().toNSString() isDirectory:YES];
  NSString* name = target.fileName().toNSString();
  NSString* baseName = target.completeBaseName().toNSString();
  const QString wanted = resolvedFolder(folder);
  const QString shownPath = target.absoluteFilePath();
  NSDate* deadline = [NSDate dateWithTimeIntervalSinceNow:std::max(1, seconds)];
  __block bool shown = false;
  __block int ticks = 0;
  // Ticks since Save was clicked; -1 before.
  __block int saved = -1;
  qInfo().noquote() << QStringLiteral("Native save panel answer armed: %1").arg(shownPath);
  NSTimer* timer = [NSTimer timerWithTimeInterval:0.2 repeats:YES block:^(NSTimer* fired) {
    NSSavePanel* panel = shownSavePanel();
    const bool late = deadline.timeIntervalSinceNow < 0;
    if (saved >= 0) {
      // After Save: the panel closes and its modal session ends.
      ++saved;
      if (panel == nil) {
        qInfo().noquote() << QStringLiteral("Native save panel closed after Save");
        [fired invalidate];
      } else if (saved == 5) {
        // Its own Save did not end the session: ended as Save would.
        NSWindow* front = NSApp.modalWindow;
        QStringList texts;
        if (front != panel) appendTexts(front.contentView, texts);
        qInfo().noquote() << QStringLiteral("Native save panel still open 1 s after Save: its session ended with OK "
                                            "(in front: %1 %2)")
                                 .arg(QString::fromNSString(NSStringFromClass([front class])),
                                      texts.join(QStringLiteral(" | ")));
        [NSApp stopModalWithCode:NSModalResponseOK];
        wakeModalLoop();
      } else if (saved >= 15) {
        qInfo().noquote() << QStringLiteral("Native save panel not answered: still open 3 s after Save; canceled");
        [fired invalidate];
        if (NSApp.modalWindow == panel) {
          [NSApp abortModal];
        } else {
          [panel cancel:nil];
        }
        wakeModalLoop();
      }
      return;
    }
    if (panel == nil) {
      if (late) {
        qInfo().noquote() << QStringLiteral("Native save panel not answered: no save panel was shown");
        [fired invalidate];
      }
      return;
    }
    const QString folderNow = resolvedFolder(panel.directoryURL);
    NSString* nameNow = panel.nameFieldStringValue;
    if (!shown) {
      shown = true;
      qInfo().noquote() << QStringLiteral("Native save panel shown: %1, modal %2, folder %3, name %4")
                               .arg(QString::fromNSString(NSStringFromClass([panel class])),
                                    NSApp.modalWindow == panel ? QStringLiteral("yes") : QStringLiteral("no"),
                                    folderNow, QString::fromNSString(nameNow));
    }
    // The name with its extension, or without it while the panel hides it.
    if (folderNow == wanted && ([nameNow isEqualToString:name] || [nameNow isEqualToString:baseName])) {
      qInfo().noquote() << QStringLiteral("Native save panel answered: %1").arg(shownPath);
      saved = 0;
      // In a turn of its own: ok: can wait for the panel's service in a loop
      // of its own, and this timer does not fire again before its block
      // returns.
      [panel performSelector:@selector(ok:)
                  withObject:nil
                  afterDelay:0
                     inModes:@[ NSModalPanelRunLoopMode, NSDefaultRunLoopMode ]];
      wakeModalLoop();
      return;
    }
    if (late) {
      qInfo().noquote() << QStringLiteral("Native save panel not answered: it showed folder %1, name %2, not %3; "
                                          "canceled")
                               .arg(folderNow, QString::fromNSString(nameNow), shownPath);
      [fired invalidate];
      [panel cancel:nil];
      return;
    }
    // Asked again each second: a remote panel takes the folder in its own
    // time.
    if (ticks++ % 5 == 0) {
      panel.directoryURL = folder;
      panel.nameFieldStringValue = name;
    }
  }];
  savePanelAnswer = timer;
  // The common modes include AppKit's modal panel mode (runModal).
  [NSRunLoop.mainRunLoop addTimer:timer forMode:NSRunLoopCommonModes];
}

#ifdef MITCAD_MAC_UI
QIcon symbolIcon(const QString& symbol, const QIcon& fallback) {
  if (symbol.isEmpty() || [NSImage imageWithSystemSymbolName:symbol.toNSString() accessibilityDescription:nil] == nil) {
    return fallback;
  }
  return QIcon(new SymbolIconEngine(symbol));
}

void showMenuImages(QMenu* menu) {
  if (menu == nullptr) {
    return;
  }
  if (@available(macOS 27.0, *)) {
    applyImageVisibility(menu->toNSMenu());
    if (menu->property("mitcad.showMenuImagesConnected").toBool()) return;
    menu->setProperty("mitcad.showMenuImagesConnected", true);
    // The native items are made (or made again) as the menu is shown.
    QObject::connect(menu, &QMenu::aboutToShow, menu, [menu] { applyImageVisibility(menu->toNSMenu()); });
  }
}

void prepareDocumentWindowPresentation(QWidget* widget, bool separate) {
  if (!widget) return;
  NSWindow* window = (__bridge NSWindow*)nativeDialogWindow(widget);
  if (!window) window = viewOf(widget).window;
  NSWindow.allowsAutomaticWindowTabbing = YES;
  window.tabbingIdentifier = @"org.mitcad.document";
  window.tabbingMode = separate ? NSWindowTabbingModeDisallowed : NSWindowTabbingModeAutomatic;
}

void minimizeDocumentWindow(QWidget* widget) {
  if (!widget) return;
  NSWindow* window = (__bridge NSWindow*)nativeDialogWindow(widget);
  if (!window) window = viewOf(widget).window;
  [window performMiniaturize:nil];
}

void enableDocumentWindowTabs(QWidget* widget, std::function<void(bool)> visibility) {
  if (!widget) return;
  NSWindow* window = viewOf(widget).window;
  if (!window) return;
  NSWindow.allowsAutomaticWindowTabbing = YES;
  window.tabbingMode = NSWindowTabbingModeAutomatic;
  window.tabbingIdentifier = @"org.mitcad.document";
  static char observerKey;
  auto* observer = (MITCADDocumentVisibilityObserver*)objc_getAssociatedObject(window, &observerKey);
  if (!observer) {
    observer = [MITCADDocumentVisibilityObserver new];
    observer->presenter = widget;
    [NSNotificationCenter.defaultCenter addObserver:observer selector:@selector(occlusionChanged:)
                                               name:NSWindowDidChangeOcclusionStateNotification object:window];
    objc_setAssociatedObject(window, &observerKey, observer, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  }
  observer->visible = std::move(visibility);
}

int documentWindowTabCount(QWidget* widget) {
  if (!widget) return 0;
  NSWindow* window = (__bridge NSWindow*)nativeDialogWindow(widget);
  if (!window) window = viewOf(widget).window;
  if (!window) return 0;
  return window.tabbedWindows ? int(window.tabbedWindows.count) : 1;
}

bool documentWindowTabSelected(QWidget* widget) {
  if (!widget || QGuiApplication::platformName() != QStringLiteral("cocoa")) return false;
  NSWindow* window = (__bridge NSWindow*)nativeDialogWindow(widget);
  if (!window) {
    // Observation must not create a Qt native handle or present a window.
    const WId handle = widget->internalWinId();
    NSView* view = handle ? (__bridge NSView*)reinterpret_cast<void*>(handle) : nil;
    window = view.window;
  }
  if (!window || ![NSApp.windows containsObject:window]) return false;
  NSWindowTabGroup* group = window.tabGroup;
  return group.windows.count <= 1 || group.selectedWindow == window;
}

bool triggerDocumentWindowMenu(QWidget* presenter, const QString& entry, QString& error) {
  error.clear();
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") || !presenter) {
    error = QStringLiteral("a UI script and an owned document presenter are required");
    return false;
  }
  QPointer<QWidget> guarded = presenter;
  NSWindow* bound = (__bridge NSWindow*)nativeDialogWindow(presenter);
  NSWindow* window = bound ? bound : viewOf(presenter).window;
  if (!window || ![NSApp.windows containsObject:window]) {
    error = QStringLiteral("the document presenter has no owned application window");
    return false;
  }
  // Resolve the presenter's own menu, independently of the foreground menu
  // installed by another document. This is programmatic target-action input,
  // not an assertion about WindowServer focus or physical menu tracking.
  NSMenu* menu = nil;
  if (bound) {
#ifdef MITCAD_MACOS_NATIVE_UI
    menu = (__bridge NSMenu*)nativeDocumentWindowMenu((__bridge void*)window);
#endif
  } else {
    QMenu* qtMenu = presenter->findChild<QMenu*>(QStringLiteral("windowMenu"));
    if (qtMenu) {
      menu = qtMenu->toNSMenu();
    }
  }
  [menu update]; // normal AppKit validation against the menu items' actual targets
  if (!guarded || ![NSApp.windows containsObject:window] || !menu) {
    error = QStringLiteral("the document presenter has no owned Window menu");
    return false;
  }
  const auto normalized = [](QString text) { return text.remove(QLatin1Char('&')).trimmed(); };
  NSMenuItem* selected = nil;
  QStringList available;
  for (NSMenuItem* item in menu.itemArray) {
    if (!item.separatorItem) available << QString::fromNSString(item.title);
    if (normalized(QString::fromNSString(item.title)) != normalized(entry)) continue;
    if (selected) {
      error = QStringLiteral("the owned Window menu entry '%1' is ambiguous").arg(entry);
      return false;
    }
    selected = item;
  }
  if (!selected) {
    error = QStringLiteral("the owned Window menu has no entry '%1' (entries: %2)")
                .arg(entry, available.join(QStringLiteral(" | ")));
    return false;
  }
  if (selected.hidden || selected.separatorItem || selected.submenu || !selected.enabled || !selected.action) {
    error = QStringLiteral("the owned Window menu entry '%1' is not actionable "
                           "(hidden %2, separator %3, submenu %4, enabled %5, action '%6', explicit target %7; "
                           "native document %8, owned window tabs %9, visible %10, key %11, application active %12, "
                           "menu auto-enables %13)")
                .arg(entry).arg(bool(selected.hidden)).arg(bool(selected.separatorItem)).arg(selected.submenu != nil)
                .arg(bool(selected.enabled))
                .arg(selected.action ? QString::fromNSString(NSStringFromSelector(selected.action)) : QStringLiteral("<none>"))
                .arg(selected.target != nil).arg(bound != nil)
                .arg(window.tabbedWindows ? int(window.tabbedWindows.count) : 1)
                .arg(bool(window.visible)).arg(NSApp.keyWindow == window).arg(bool(NSApp.active))
                .arg(bool(menu.autoenablesItems));
    return false;
  }
  id target = selected.target;
  if (bound) {
    // Observe the production item's owner instead of repairing it in the
    // test helper: validation and dispatch must use that same real target.
    id expected = nil;
    const SEL action = selected.action;
    if (action == @selector(toggleTabBar:) || action == @selector(toggleTabOverview:) ||
        action == @selector(mergeAllWindows:) || action == @selector(performZoom:)) expected = window;
    else if (action == @selector(arrangeInFront:)) expected = NSApp;
    if (!expected || target != expected) {
      error = QStringLiteral("the native Window menu entry '%1' has no matching owned system target").arg(entry);
      return false;
    }
  } else target = [NSApp targetForAction:selected.action to:target from:selected];
  // Qt's actual NSMenuItem routes to its normal menu-action receiver, whose
  // QAction callback already retains the owning presenter by QPointer.
  if (!target || ![target respondsToSelector:selected.action] ||
      ![NSApp sendAction:selected.action to:target from:selected]) {
    error = QStringLiteral("the owned Window menu entry '%1' could not dispatch").arg(entry);
    return false;
  }
  return true;
}

void addDocumentWindowTabActions(QMenu* menu, QWidget* presenter) {
  if (!menu || !presenter) return;
  QPointer<QWidget> guarded = presenter;
  const auto add = [menu, guarded](const QString& label, SEL selector) {
    QAction* action = menu->addAction(label);
    QObject::connect(action, &QAction::triggered, menu, [guarded, selector] {
      if (!guarded) return;
      NSWindow* window = viewOf(guarded).window;
      if (selector == @selector(arrangeInFront:)) [NSApp arrangeInFront:nil];
      else if (window) [NSApp sendAction:selector to:window from:nil];
    });
  };
  menu->addSeparator();
  add(QObject::tr("Show Tab Bar"), @selector(toggleTabBar:));
  add(QObject::tr("Show All Tabs"), @selector(toggleTabOverview:));
  add(QObject::tr("Merge All Windows"), @selector(mergeAllWindows:));
  add(QObject::tr("Zoom"), @selector(performZoom:));
  add(QObject::tr("Bring All to Front"), @selector(arrangeInFront:));
}

void hideNativeTitle(QWidget* window) {
  if (window == nullptr) {
    return;
  }
  NSView* view = viewOf(window);
  NSWindow* native = view.window;
  if (native == nil) {
    return;
  }
  native.tabbingMode = NSWindowTabbingModeAutomatic;
  native.tabbingIdentifier = @"org.mitcad.document";
  native.titleVisibility = NSWindowTitleHidden;
  native.titlebarAppearsTransparent = YES;
}

void hideMenuImages(QMenu* menu) {
  if (menu == nullptr) {
    return;
  }
  // The submenus make their native items when they show, which the parent's
  // aboutToShow does not reach.
  QList<QMenu*> menus = menu->findChildren<QMenu*>();
  menus.prepend(menu);
  for (QMenu* each : menus) {
    applyImageHiding(each->toNSMenu());
    if (each->property("mitcad.hideMenuImagesConnected").toBool()) continue;
    each->setProperty("mitcad.hideMenuImagesConnected", true);
    QObject::connect(each, &QMenu::aboutToShow, each, [each] { applyImageHiding(each->toNSMenu()); });
  }
}

bool glassAvailable() {
  if (QGuiApplication::platformName() != QStringLiteral("cocoa")) return false;
  if (@available(macOS 26.0, *)) {
    return NSClassFromString(@"NSGlassEffectView") != nil;
  }
  return false;
}

void setGlassCornerRadius(QWidget* card, qreal cornerRadius) {
  if (@available(macOS 26.0, *)) {
    NSView* view = viewOf(card);
    if (auto* glass = static_cast<NSGlassEffectView*>(glassViewOf(view))) {
      if (glass.cornerRadius != cornerRadius) {
        glass.cornerRadius = cornerRadius;
        [view.window invalidateShadow];
      }
    }
  }
}

void attachGlassWindow(QWidget* card, QWidget* mainWindow, qreal cornerRadius) {
  if (@available(macOS 26.0, *)) {
    if (card == nullptr || mainWindow == nullptr || !glassAvailable()) {
      return;
    }
    NSView* view = viewOf(card);
    NSWindow* native = view.window;
    NSWindow* parent = viewOf(mainWindow).window;
    if (native == nil || parent == nil) {
      return;
    }
    // Transparent window, the system's shadow and rounded glass.
    native.opaque = NO;
    native.backgroundColor = NSColor.clearColor;
    native.hasShadow = YES;
    // A tool window is a panel that hides when the application is not
    // active; the cards stay with the main window.
    if ([native isKindOfClass:[NSPanel class]]) {
      static_cast<NSPanel*>(native).hidesOnDeactivate = NO;
    }
    // Not a window of its own for the user: not in the Window menu, not in
    // the window cycle or Exposé, and in the full screen space of its parent.
    native.excludedFromWindowsMenu = YES;
    native.collectionBehavior = NSWindowCollectionBehaviorTransient | NSWindowCollectionBehaviorIgnoresCycle |
                                NSWindowCollectionBehaviorFullScreenAuxiliary;
    if (glassViewOf(view) == nil) {
      NSGlassEffectView* glass = [[NSGlassEffectView alloc] initWithFrame:view.frame];
      glass.cornerRadius = cornerRadius;
      glass.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
      // Below Qt's view, which draws the card's content (and nothing else)
      // over it; the glass itself cannot host Qt's view.
      [view.superview addSubview:glass positioned:NSWindowBelow relativeTo:view];
    } else {
      setGlassCornerRadius(card, cornerRadius);
    }
    if (native.parentWindow != parent) {
      [parent addChildWindow:native ordered:NSWindowAbove];
    }
    [native invalidateShadow];
  }
}

#endif // MITCAD_MAC_UI

bool captureOwnWindows(const QString& path, QRectF* capturedBounds) {
  // Obsoleted in the macOS 15 SDK (screen capture moved to ScreenCaptureKit,
  // which needs the user's permission), still there and enough for the
  // application's own windows: looked up at run time.
  using CreateImageFromArray = CGImageRef (*)(CGRect, CFArrayRef, CGWindowImageOption);
  auto fromArray = reinterpret_cast<CreateImageFromArray>(dlsym(RTLD_DEFAULT, "CGWindowListCreateImageFromArray"));
  if (fromArray == nullptr) {
    return false;
  }
  std::vector<const void*> numbers; // the window numbers themselves, not objects
  CGRect bounds = CGRectNull;
  NSArray* infos = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
  const pid_t self = getpid();
  for (NSDictionary* info in infos) {
    if ([info[(id)kCGWindowOwnerPID] intValue] != self) {
      continue;
    }
    CGRect rect;
    if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds], &rect) ||
        rect.size.width < 8 || rect.size.height < 8) {
      continue;
    }
    numbers.push_back(reinterpret_cast<const void*>(uintptr_t([info[(id)kCGWindowNumber] unsignedIntValue])));
    bounds = CGRectUnion(bounds, rect);
  }
  if (numbers.empty()) {
    return false;
  }
  // The shadows are outside the windows' bounds.
  bounds = CGRectInset(bounds, -48, -48);
  CFArrayRef windows = CFArrayCreate(nullptr, numbers.data(), CFIndex(numbers.size()), nullptr);
  CGImageRef image = fromArray(bounds, windows, kCGWindowImageBestResolution);
  CFRelease(windows);
  if (image == nullptr) {
    return false;
  }
  QImage result(int(CGImageGetWidth(image)), int(CGImageGetHeight(image)), QImage::Format_ARGB32_Premultiplied);
  result.fill(Qt::transparent);
  CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
  CGContextRef context = CGBitmapContextCreate(result.bits(), size_t(result.width()), size_t(result.height()), 8,
                                               size_t(result.bytesPerLine()), space,
                                               kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Host);
  CGColorSpaceRelease(space);
  if (context != nullptr) {
    CGContextDrawImage(context, CGRectMake(0, 0, result.width(), result.height()), image);
    CGContextRelease(context);
  }
  CGImageRelease(image);
  const bool saved = context != nullptr && result.save(path);
  if (saved && capturedBounds != nullptr) {
    *capturedBounds = QRectF(bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height);
  }
  return saved;
}

bool chooseTestPopup(const QString& title, const std::function<void()>& open,
                     const std::function<bool()>& qtPopupVisible, QString& error,
                     const std::function<void()>& nativeClosed) {
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
    error = QStringLiteral("native popup instrumentation requires the in-process UI driver");
    return false;
  }
  __block NSMenu* tracked = nil;
  __block NSTimer* response = nil;
  __block bool began = false;
  __block bool ended = false;
  __block bool selected = false;
  __block QStringList available;
  const auto text = [](NSString* value) { return QString::fromNSString(value).remove(QLatin1Char('&')).trimmed(); };
  const QString wanted = QString(title).remove(QLatin1Char('&')).trimmed();
  NSNotificationCenter* center = NSNotificationCenter.defaultCenter;
  id begin = [center addObserverForName:NSMenuDidBeginTrackingNotification object:nil queue:nil
      usingBlock:^(NSNotification* notification) {
    if (began || ![notification.object isKindOfClass:NSMenu.class]) return;
    began = true;
    tracked = notification.object;
    response = [NSTimer timerWithTimeInterval:0.05 repeats:NO block:^(NSTimer* timer) {
      (void)timer;
      [tracked update];
      for (NSInteger index = 0; index < tracked.numberOfItems; ++index) {
        NSMenuItem* item = [tracked itemAtIndex:index];
        available << QStringLiteral("%1 (enabled=%2)").arg(text(item.title)).arg(bool(item.enabled));
        if (text(item.title) == wanted && item.enabled && item.action && !item.submenu && !item.separatorItem) {
          selected = true;
          [tracked performActionForItemAtIndex:index];
          break;
        }
      }
      [tracked cancelTracking];
    }];
    [NSRunLoop.currentRunLoop addTimer:response forMode:NSEventTrackingRunLoopMode];
    [NSRunLoop.currentRunLoop addTimer:response forMode:NSRunLoopCommonModes];
  }];
  id end = [center addObserverForName:NSMenuDidEndTrackingNotification object:nil queue:nil
      usingBlock:^(NSNotification* notification) {
    if (notification.object != tracked || ended) return;
    ended = true;
    if (selected && nativeClosed) nativeClosed();
  }];
  open();
  QElapsedTimer deadline;
  deadline.start();
  while (!ended && (began || !qtPopupVisible()) && deadline.elapsed() < 6000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 25);
    [NSRunLoop.currentRunLoop runMode:NSDefaultRunLoopMode beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
  }
  [response invalidate];
  [center removeObserver:begin];
  [center removeObserver:end];
  if (!began && qtPopupVisible()) return false;
  if (!began || !ended || !selected) {
    if (tracked) [tracked cancelTracking];
    error = QStringLiteral("native Qt choice did not select enabled '%1' after complete tracking: %2")
        .arg(title, available.join(QStringLiteral(" | ")));
    return false;
  }
  return true;
}

QString urlSchemeHandler(const QString& scheme) {
  @autoreleasepool {
    NSURL* url = [NSURL URLWithString:[scheme.toNSString() stringByAppendingString:@"://open"]];
    if (url == nil) return QString();
    NSURL* application = [NSWorkspace.sharedWorkspace URLForApplicationToOpenURL:url];
    return application == nil ? QString() : QString::fromNSString(application.path);
  }
}

SchemeHandlerResult setUrlSchemeHandler(const QString& scheme, int timeoutMs) {
  if (@available(macOS 12.0, *)) {
    // Launch Services answers on a queue of its own: waited for here, at
    // most timeoutMs (the block may still end later; its result is then
    // not read).
    dispatch_semaphore_t answered = dispatch_semaphore_create(0);
    __block SchemeHandlerResult result = SchemeHandlerResult::Refused;
    [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL
                                       toOpenURLsWithScheme:scheme.toNSString()
                                          completionHandler:^(NSError* error) {
      result = error == nil ? SchemeHandlerResult::Done : SchemeHandlerResult::Refused;
      dispatch_semaphore_signal(answered);
    }];
    const dispatch_time_t deadline =
        dispatch_time(DISPATCH_TIME_NOW, static_cast<int64_t>(timeoutMs) * static_cast<int64_t>(NSEC_PER_MSEC));
    if (dispatch_semaphore_wait(answered, deadline) != 0) return SchemeHandlerResult::NoAnswer;
    return result;
  }
  return SchemeHandlerResult::TooOld;
}

bool screenCaptureAllowed() {
  if (CGPreflightScreenCaptureAccess()) {
    return true;
  }
  // Asked once per run: the system shows its prompt the first time only,
  // and a refusal is not asked again in a loop. Never in a UI test's run
  // (MITCAD_TEST_INPUT), which nobody is there to answer.
  static bool asked = !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT");
  if (!asked) {
    asked = true;
    return CGRequestScreenCaptureAccess();
  }
  return false;
}

// View › Full Screen (mitcad#3150): the NSWindow of the top-level window
// that shows `widget`, nil before it has one.
static NSWindow* systemWindowOf(QWidget* widget) {
  // Offscreen Qt window ids are opaque integers, not Cocoa objects.
  if (QGuiApplication::platformName() != QStringLiteral("cocoa")) return nil;
  QWidget* top = widget != nullptr ? widget->window() : nullptr;
  const WId handle = top != nullptr ? top->internalWinId() : 0;
  if (handle == 0) return nil;
  NSView* view = (__bridge NSView*)reinterpret_cast<void*>(handle);
  return view.window;
}

void followSystemFullScreen(QWidget* widget, QObject* context, std::function<void(bool, bool)> changed) {
  if (widget == nullptr || context == nullptr || !changed) return;
  // Every window's notifications, filtered by the window that shows the
  // widget when one arrives: the widget may not have its window yet, or
  // move to another one.
  QPointer<QWidget> guarded = widget;
  auto notify = [guarded, changed](NSNotification* note, bool on, bool ended) {
    if (guarded && note.object != nil && note.object == systemWindowOf(guarded.data())) changed(on, ended);
  };
  NSNotificationCenter* center = NSNotificationCenter.defaultCenter;
  id entering = [center addObserverForName:NSWindowWillEnterFullScreenNotification object:nil queue:nil
                                usingBlock:^(NSNotification* note) { notify(note, true, false); }];
  id entered = [center addObserverForName:NSWindowDidEnterFullScreenNotification object:nil queue:nil
                               usingBlock:^(NSNotification* note) { notify(note, true, true); }];
  id leaving = [center addObserverForName:NSWindowWillExitFullScreenNotification object:nil queue:nil
                               usingBlock:^(NSNotification* note) { notify(note, false, false); }];
  id left = [center addObserverForName:NSWindowDidExitFullScreenNotification object:nil queue:nil
                            usingBlock:^(NSNotification* note) { notify(note, false, true); }];
  QObject::connect(context, &QObject::destroyed, [entering, entered, leaving, left] {
    NSNotificationCenter* center = NSNotificationCenter.defaultCenter;
    [center removeObserver:entering];
    [center removeObserver:entered];
    [center removeObserver:leaving];
    [center removeObserver:left];
  });
}

bool toggleSystemFullScreen(QWidget* widget, QString& error) {
  error.clear();
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
    error = QStringLiteral("only a UI script turns the system's full screen");
    return false;
  }
  NSWindow* window = systemWindowOf(widget);
  if (window == nil) {
    error = QStringLiteral("the design has no shown system window");
    return false;
  }
  [window toggleFullScreen:nil];
  return true;
}

bool inSystemFullScreen(QWidget* widget) {
  NSWindow* window = systemWindowOf(widget);
  return window != nil && (window.styleMask & NSWindowStyleMaskFullScreen) != 0;
}

bool shownTogether(QWidget* window, QWidget* other) {
  NSWindow* one = systemWindowOf(window);
  NSWindow* two = systemWindowOf(other);
  return one != nil && two != nil && one.visible && two.visible && one.onActiveSpace && two.onActiveSpace &&
         one.screen != nil && [one.screen isEqual:two.screen];
}

// The collection behaviour a window had before setFullScreenAuxiliary.
static const char kBehaviorBefore = 0;

void setFullScreenAuxiliary(QWidget* widget, bool on) {
  NSWindow* window = systemWindowOf(widget);
  if (window == nil) return;
  NSNumber* before = objc_getAssociatedObject(window, &kBehaviorBefore);
  if (on == (before != nil)) return;
  if (!on) {
    window.collectionBehavior = before.unsignedIntegerValue;
    objc_setAssociatedObject(window, &kBehaviorBefore, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    return;
  }
  objc_setAssociatedObject(window, &kBehaviorBefore, @(window.collectionBehavior), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  NSWindowCollectionBehavior behavior = window.collectionBehavior;
  behavior &= ~(NSWindowCollectionBehaviorFullScreenPrimary | NSWindowCollectionBehaviorFullScreenNone |
                NSWindowCollectionBehaviorCanJoinAllSpaces);
  behavior |= NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorMoveToActiveSpace;
  window.collectionBehavior = behavior;
}

void attachAbove(QWidget* widget, QWidget* parentWidget) {
  NSWindow* window = systemWindowOf(widget);
  NSWindow* parent = systemWindowOf(parentWidget);
  if (window == nil || parent == nil || window == parent || window.parentWindow == parent) return;
  if (window.parentWindow != nil) [window.parentWindow removeChildWindow:window];
  [parent addChildWindow:window ordered:NSWindowAbove];
}

void detachFromParent(QWidget* widget) {
  NSWindow* window = systemWindowOf(widget);
  if (window.parentWindow != nil) [window.parentWindow removeChildWindow:window];
}

bool settingsPlaced(QWidget* widget, QWidget* design, bool over, QString& detail) {
  NSWindow* window = systemWindowOf(widget);
  NSWindow* host = systemWindowOf(design);
  if (window == nil || host == nil) {
    detail = QStringLiteral("no system window");
    return false;
  }
  const auto yes = [](bool value) { return value ? QStringLiteral("yes") : QStringLiteral("no"); };
  const bool hostFull = (host.styleMask & NSWindowStyleMaskFullScreen) != 0;
  const bool ownFull = (window.styleMask & NSWindowStyleMaskFullScreen) != 0;
  const bool auxiliary = (window.collectionBehavior & NSWindowCollectionBehaviorFullScreenAuxiliary) != 0;
  const bool attached = window.parentWindow == host;
  detail = QStringLiteral("design: shown %1, active Space %2, full screen %3; window: shown %4, active Space %5, "
                          "full screen %6, auxiliary %7, attached %8, has a parent %9")
               .arg(yes(host.visible), yes(host.onActiveSpace), yes(hostFull), yes(window.visible),
                    yes(window.onActiveSpace), yes(ownFull), yes(auxiliary), yes(attached),
                    yes(window.parentWindow != nil));
  if (!host.visible || !host.onActiveSpace || !window.visible || !window.onActiveSpace || ownFull) return false;
  return over ? hostFull && auxiliary && attached : !hostFull && !auxiliary && window.parentWindow == nil;
}

void followActiveSpace(QObject* context, std::function<void()> changed) {
  if (context == nullptr || !changed) return;
  NSNotificationCenter* center = NSWorkspace.sharedWorkspace.notificationCenter;
  id observer = [center addObserverForName:NSWorkspaceActiveSpaceDidChangeNotification object:nil queue:nil
                                usingBlock:^(NSNotification*) { changed(); }];
  QObject::connect(context, &QObject::destroyed,
                   [observer] { [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:observer]; });
}

namespace {
// The last item of the system's menu bar clicked with Command alone held;
// not valid when there is none, or it was taken.
QElapsedTimer commandMenuClick;
// Qt runs the item's action from its event loop, right after the click. A
// click on an item that is no command is not taken for the next one.
constexpr qint64 kMenuClickMs = 500;
} // namespace

void watchMenuClicks() {
  static id observer = nil;
  if (observer != nil) return;
  observer = [NSNotificationCenter.defaultCenter
      addObserverForName:NSMenuWillSendActionNotification
                  object:nil
                   queue:nil
              usingBlock:^(NSNotification*) {
                NSEvent* event = NSApp.currentEvent;
                const NSEventModifierFlags keys = NSEventModifierFlagCommand | NSEventModifierFlagShift |
                                                  NSEventModifierFlagOption | NSEventModifierFlagControl;
                commandMenuClick.invalidate();
                if (event != nil && event.type == NSEventTypeLeftMouseUp &&
                    (event.modifierFlags & keys) == NSEventModifierFlagCommand) {
                  commandMenuClick.start();
                }
              }];
}

bool takeCommandMenuClick() {
  const bool clicked = commandMenuClick.isValid() && commandMenuClick.elapsed() < kMenuClickMs;
  commandMenuClick.invalidate();
  return clicked;
}

bool chooseSystemMenuItem(const QString& title, QString& error) {
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
    error = QStringLiteral("only a UI script chooses an item of the system's menu bar");
    return false;
  }
  const QRegularExpression pattern(title);
  if (!pattern.isValid()) {
    error = QStringLiteral("not a regular expression: %1").arg(title);
    return false;
  }
  std::function<bool(NSMenu*)> choose = [&](NSMenu* menu) -> bool {
    [menu update];
    for (NSMenuItem* item in menu.itemArray) {
      if (item.submenu != nil) {
        if (choose(item.submenu)) return true;
      } else if (!item.hidden && item.enabled && pattern.match(QString::fromNSString(item.title)).hasMatch()) {
        [menu performActionForItemAtIndex:[menu indexOfItem:item]];
        return true;
      }
    }
    return false;
  };
  if (NSApp.mainMenu != nil && choose(NSApp.mainMenu)) return true;
  error = QStringLiteral("no enabled item of the system's menu bar matches '%1'").arg(title);
  return false;
}

#ifdef MITCAD_MAC_UI
void showAboutPanel(const QString& credits) {
  NSMutableDictionary* options = [NSMutableDictionary dictionary];
  // The program's name, not the application name "Mitcad" that keys the
  // settings (mitcad#822).
  options[NSAboutPanelOptionApplicationName] = @"MitCad";
  options[NSAboutPanelOptionApplicationVersion] = QCoreApplication::applicationVersion().toNSString();
  // The credits' HTML in the system font and colours (the colour of labels
  // follows the light and dark appearance).
  const QString html = QStringLiteral("<style>body { font-family: -apple-system; font-size: 11px; } "
                                      "ul { margin-top: 0; padding-left: 14px; }</style>%1")
                           .arg(credits);
  NSData* data = [html.toNSString() dataUsingEncoding:NSUTF8StringEncoding];
  NSMutableAttributedString* text = [[NSMutableAttributedString alloc]
      initWithHTML:data
           options:@{NSCharacterEncodingDocumentAttribute : @(NSUTF8StringEncoding)}
documentAttributes:nil];
  if (text != nil) {
    [text addAttribute:NSForegroundColorAttributeName
                 value:NSColor.labelColor
                 range:NSMakeRange(0, text.length)];
    options[NSAboutPanelOptionCredits] = text;
  }
  [NSApp orderFrontStandardAboutPanelWithOptions:options];
}

#endif // MITCAD_MAC_UI
} // namespace mitcad::mac
