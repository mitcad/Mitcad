// SPDX-License-Identifier: MIT
// Test steps for card widths and windows within the screen (mitcad#818):
// expect-dialog-fits for a Qt dialog, and the native macOS steps
// native-card-width, expect-native-card-width, expect-native-name-fits,
// native-screen-limit and expect-native-window-fits (TestDriver.hpp); the
// left column's native-column-split and expect-native-card-height
// (mitcad#1020); expect-widget-whole for a Qt widget shown whole
// (mitcad#1590); expect-window-place and expect-window-on-screen for the
// design window's kept place (mitcad#1710) and expect-window-covers-screen
// for a restored full screen (mitcad#3392) or maximized state
// (mitcad#3503); expect-texts-whole for every
// text of a dialog or a panel shown whole (mitcad#2851);
// expect-mnemonics-unique for a dialog's shortcut letters each on one
// label or button (mitcad#3068); expect-ampersands-hidden for no label
// showing its & as text (mitcad#4886).
#include "TestDriver.hpp"

#include <algorithm>
#include <cstdlib>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QKeySequence>
#include <QLabel>
#include <QMap>
#include <QPoint>
#include <QRadioButton>
#include <QRect>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QSize>
#include <QSizePolicy>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionComboBox>
#include <QTextDocument>
#include <QToolButton>
#include <QWidget>
#include <QtLogging>

#include "../platform/NativeTestInput.hpp"
#include "../platform/WindowsFrame.hpp"
#include "FitToScreen.hpp"
#include "PickerComboBox.hpp"

namespace mitcad {
namespace {

bool toInt(const QString& text, int& value) {
  bool ok = false;
  value = text.trimmed().toInt(&ok);
  return ok;
}

// A shown Qt window within its screen's available area (frame included) and
// at most `most` (when valid); its dialog buttons visible and outside any
// scroll area; its scroll areas able to scroll to the end of their contents.
// A window that is not a dialog (the macOS Settings window, mitcad#3890,
// which applies a change as it is made and has no OK or Cancel) needs no
// dialog buttons; any it has are checked as a dialog's.
bool dialogFits(QWidget* window, const QSize& most, QString& detail) {
  if (window == nullptr || !window->isVisible() || window->screen() == nullptr) {
    detail = QStringLiteral("no visible dialog");
    return false;
  }
  const QRect available = screenRoomOf(window); // or the step screen-room's
  const QRect frame = window->frameGeometry();
  detail = QStringLiteral("frame %1,%2 %3x%4 in the available %5,%6 %7x%8")
               .arg(frame.x()).arg(frame.y()).arg(frame.width()).arg(frame.height())
               .arg(available.x()).arg(available.y()).arg(available.width()).arg(available.height());
  // A dialog held to a size may be larger than a screen smaller than that
  // size (mitcad#6349: 1366 x 690, the smallest supported screen's room, on
  // a test desktop of 1024 x 768): its size alone is checked there.
  const bool roomy = !most.isValid() || (available.width() >= most.width() && available.height() >= most.height());
  if (roomy && !available.adjusted(-1, -1, 1, 1).contains(frame)) {
    return false;
  }
  if (most.isValid() && (window->width() > most.width() || window->height() > most.height())) {
    detail += QStringLiteral(", larger than %1x%2").arg(most.width()).arg(most.height());
    return false;
  }
  int buttons = 0;
  for (QDialogButtonBox* box : window->findChildren<QDialogButtonBox*>()) {
    if (!box->isVisible()) {
      continue;
    }
    for (QWidget* parent = box->parentWidget(); parent != nullptr && parent != window; parent = parent->parentWidget()) {
      if (qobject_cast<QScrollArea*>(parent) != nullptr) {
        detail += QStringLiteral(", its buttons scroll with its body");
        return false;
      }
    }
    for (QAbstractButton* button : box->buttons()) {
      if (!button->isVisible()) {
        continue;
      }
      const QRect rect(button->mapTo(window, QPoint(0, 0)), button->size());
      if (!window->rect().contains(rect) || button->visibleRegion().isEmpty()) {
        detail += QStringLiteral(", the button '%1' is clipped").arg(button->text());
        return false;
      }
      ++buttons;
    }
  }
  if (buttons == 0 && qobject_cast<QDialog*>(window) != nullptr) {
    detail += QStringLiteral(", no visible dialog buttons");
    return false;
  }
  for (QScrollArea* area : window->findChildren<QScrollArea*>()) {
    const QWidget* inner = area->widget();
    if (!area->isVisible() || inner == nullptr) {
      continue;
    }
    const int hidden = inner->height() - area->viewport()->height();
    if (hidden > 1 && area->verticalScrollBar()->maximum() < hidden - 1) {
      detail += QStringLiteral(", %1 of '%2' cannot be scrolled into view").arg(hidden).arg(area->objectName());
      return false;
    }
  }
  return true;
}

// The one visible widget named `name` in `window` shown whole (mitcad#1590):
// as high as its text needs at its width (heightForWidth; without wrapped
// text, its minimum height) and cut by none of its parents up to the
// window, scroll areas' views included. In its own scroll area (it is the
// area's widget) it counts as whole when that area's view is whole, at least
// a line of the widget's text high, and scrolls to the widget's end.
bool widgetWhole(QWidget* window, const QString& name, QString& detail) {
  if (window == nullptr) {
    detail = QStringLiteral("no window");
    return false;
  }
  QWidget* widget = nullptr;
  for (QWidget* candidate : window->findChildren<QWidget*>(name)) {
    if (!candidate->isVisible()) {
      continue;
    }
    if (widget != nullptr) {
      detail = QStringLiteral("several visible widgets '%1'").arg(name);
      return false;
    }
    widget = candidate;
  }
  if (widget == nullptr) {
    detail = QStringLiteral("no visible widget '%1'").arg(name);
    return false;
  }
  detail = QStringLiteral("'%1' %2x%3").arg(name).arg(widget->width()).arg(widget->height());
  if (widget->hasHeightForWidth()) {
    const int needed = widget->heightForWidth(widget->width());
    detail += QStringLiteral(", its text %1 high").arg(needed);
    if (needed > widget->height()) {
      detail += QStringLiteral(": cut");
      return false;
    }
  } else if (widget->height() < widget->minimumSizeHint().height()) {
    // A squeezed button cuts its text.
    detail += QStringLiteral(", below its minimum height %1").arg(widget->minimumSizeHint().height());
    return false;
  }
  const int line = widget->fontMetrics().lineSpacing();
  int scrolled = 0;
  QWidget* current = widget;
  QRect rect = widget->rect();
  while (current != window && !current->isWindow()) {
    QWidget* parent = current->parentWidget();
    if (parent == nullptr) {
      break;
    }
    rect.translate(current->pos());
    auto* area = qobject_cast<QScrollArea*>(parent->parentWidget());
    if (area != nullptr && area->viewport() == parent && area->widget() == widget) {
      // The widget's own scroll area (a long text's): clipped by the view,
      // but reachable by scrolling. In any other scroll area it must be in
      // view.
      const int hidden = area->widget()->height() - parent->height();
      if (parent->height() < line || (hidden > 1 && area->verticalScrollBar()->maximum() < hidden - 1)) {
        detail += QStringLiteral(", its scroll area '%1' %2 high, %3 of it out of reach")
                      .arg(area->objectName()).arg(parent->height()).arg(std::max(0, hidden));
        return false;
      }
      ++scrolled;
      rect = parent->rect();
    } else if (!parent->rect().contains(rect)) {
      detail += QStringLiteral(", cut by '%1' (%2)")
                    .arg(parent->objectName(), QString::fromLatin1(parent->metaObject()->className()));
      return false;
    }
    current = parent;
  }
  if (scrolled > 0) {
    detail += QStringLiteral(", in %1 scroll area(s)").arg(scrolled);
  }
  return true;
}

// A button's text as it is shown: its mnemonic marks (&) left out, a
// doubled one shown as one.
QString withoutMnemonic(const QString& text) {
  QString shown;
  shown.reserve(text.size());
  for (qsizetype i = 0; i < text.size(); ++i) {
    if (text.at(i) == QLatin1Char('&') && i + 1 < text.size()) {
      ++i;
    }
    shown.append(text.at(i));
  }
  return shown;
}

// By how many pixels a visible widget's text is wider (a wrapped label's:
// higher) than the room it has (0: shown whole), its text in `text`
// (mitcad#2851): a label's at its width; a push button's, check box's or
// radio button's with its icon and indicator; a closed drop-down's chosen
// entry in its field. -1 for what is not counted: no text, an editable
// field, a drop-down that elides its entry on purpose
// (MiddleElideComboBox), a widget allowed to be cut (horizontal size policy
// Ignored), tool buttons (the toolbar's labels have their own check).
int textShortfall(QWidget* widget, QString& text) {
  if (widget->sizePolicy().horizontalPolicy() == QSizePolicy::Ignored) {
    return -1;
  }
  const QFontMetrics metrics = widget->fontMetrics();
  const QStyle* style = widget->style();
  if (auto* label = qobject_cast<QLabel*>(widget)) {
    text = label->text();
    if (text.isEmpty()) {
      return -1;
    }
    if (label->wordWrap()) {
      return std::max(0, label->heightForWidth(label->width()) - label->height());
    }
    // A label that does not wrap needs its whole text's width (its minimum
    // size hint, mnemonic and margins counted).
    return std::max(0, label->minimumSizeHint().width() - label->width());
  }
  if (auto* combo = qobject_cast<QComboBox*>(widget)) {
    text = combo->currentText();
    if (text.isEmpty() || combo->isEditable() || dynamic_cast<const MiddleElideComboBox*>(combo) != nullptr) {
      return -1;
    }
    QStyleOptionComboBox option;
    option.initFrom(combo);
    option.editable = false;
    option.frame = combo->hasFrame();
    option.currentText = text;
    option.currentIcon = combo->itemIcon(combo->currentIndex());
    option.iconSize = combo->iconSize();
    option.subControls = QStyle::SC_All;
    const QRect field = style->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, combo);
    const int icon = option.currentIcon.isNull() ? 0 : option.iconSize.width() + 4;
    return std::max(0, metrics.horizontalAdvance(text) + icon - field.width());
  }
  auto* button = qobject_cast<QAbstractButton*>(widget);
  if (button == nullptr || qobject_cast<QToolButton*>(widget) != nullptr) {
    return -1;
  }
  text = withoutMnemonic(button->text());
  if (text.isEmpty()) {
    return -1;
  }
  int needed = metrics.horizontalAdvance(text) + (button->icon().isNull() ? 0 : button->iconSize().width() + 4);
  if (qobject_cast<QCheckBox*>(widget) != nullptr) {
    needed += style->pixelMetric(QStyle::PM_IndicatorWidth, nullptr, widget) +
              style->pixelMetric(QStyle::PM_CheckBoxLabelSpacing, nullptr, widget);
  } else if (qobject_cast<QRadioButton*>(widget) != nullptr) {
    needed += style->pixelMetric(QStyle::PM_ExclusiveIndicatorWidth, nullptr, widget) +
              style->pixelMetric(QStyle::PM_RadioButtonLabelSpacing, nullptr, widget);
  } else {
    needed += 2 * style->pixelMetric(QStyle::PM_DefaultFrameWidth, nullptr, widget);
  }
  return std::max(0, needed - button->width());
}

// Every visible text in `window`, or in its visible widgets named `name`
// (the widget's own too, a check box's), shown whole (mitcad#2851: what a
// picture of a translated layout would show cut): labels, buttons, check boxes and the closed drop-downs'
// chosen entries, by textShortfall, a pixel's slack. Widgets inside an
// item view (its cells' editors) are left out.
bool textsWhole(QWidget* window, const QString& name, QString& detail) {
  if (window == nullptr) {
    detail = QStringLiteral("no window");
    return false;
  }
  QList<QWidget*> scopes;
  if (name.isEmpty()) {
    scopes.append(window);
  } else {
    for (QWidget* candidate : window->findChildren<QWidget*>(name)) {
      if (candidate->isVisible()) {
        scopes.append(candidate);
      }
    }
  }
  if (scopes.isEmpty()) {
    detail = QStringLiteral("no visible widget '%1'").arg(name);
    return false;
  }
  int texts = 0;
  QStringList cut;
  for (QWidget* scope : scopes) {
    QList<QWidget*> widgets = scope->findChildren<QWidget*>();
    widgets.prepend(scope);
    for (QWidget* widget : widgets) {
      if (!widget->isVisible()) {
        continue;
      }
      bool inView = false;
      for (QWidget* parent = widget->parentWidget(); parent != nullptr && parent != scope;
           parent = parent->parentWidget()) {
        inView = inView || qobject_cast<QAbstractItemView*>(parent) != nullptr;
      }
      QString text;
      const int shortfall = inView ? -1 : textShortfall(widget, text);
      if (shortfall < 0) {
        continue;
      }
      ++texts;
      if (shortfall > 1) {
        cut.append(QStringLiteral("'%1' (%2 '%3', %4x%5) %6 px short")
                       .arg(text, QString::fromLatin1(widget->metaObject()->className()), widget->objectName())
                       .arg(widget->width())
                       .arg(widget->height())
                       .arg(shortfall));
      }
    }
  }
  detail = QStringLiteral("%1 text(s) in '%2'").arg(texts).arg(name.isEmpty() ? window->windowTitle() : name);
  if (texts == 0) {
    detail += QStringLiteral(", none shown");
    return false;
  }
  if (!cut.isEmpty()) {
    detail += QStringLiteral(", cut: ") + cut.join(QStringLiteral("; "));
    return false;
  }
  return true;
}

// Every shortcut letter (mnemonic) of `window`'s visible labels with a buddy
// and visible buttons on one of them only (mitcad#3068: Alt+N went to Icon
// size and Convergence in turn). A hidden page of a stack is left out, as Qt
// leaves out its shortcuts. So are the buttons of a dialog button box: the
// platform theme gives the standard ones their letters (or none). On macOS
// Qt reads no mnemonics, so nothing is counted there. `detail` counts the
// letters or names the texts that share one.
bool mnemonicsUnique(QWidget* window, QString& detail) {
  if (window == nullptr) {
    detail = QStringLiteral("no window");
    return false;
  }
  QMap<QString, QStringList> texts; // the key (Alt+N) → the texts with it
  int letters = 0;
  for (QWidget* widget : window->findChildren<QWidget*>()) {
    if (!widget->isVisible()) {
      continue;
    }
    QString text;
    if (auto* label = qobject_cast<QLabel*>(widget)) {
      if (label->buddy() == nullptr) {
        continue;
      }
      text = label->text();
    } else if (auto* button = qobject_cast<QAbstractButton*>(widget)) {
      bool standard = false;
      for (QWidget* parent = widget->parentWidget(); parent != nullptr && parent != window;
           parent = parent->parentWidget()) {
        standard = standard || qobject_cast<QDialogButtonBox*>(parent) != nullptr;
      }
      if (standard) {
        continue;
      }
      text = button->text();
    } else {
      continue;
    }
    const QKeySequence key = QKeySequence::mnemonic(text);
    if (key.isEmpty()) {
      continue;
    }
    ++letters;
    texts[key.toString(QKeySequence::PortableText)].append(QStringLiteral("'%1'").arg(withoutMnemonic(text)));
  }
  QStringList shared;
  for (auto it = texts.cbegin(); it != texts.cend(); ++it) {
    if (it.value().size() > 1) {
      shared.append(QStringLiteral("%1 on %2").arg(it.key(), it.value().join(QStringLiteral(" and "))));
    }
  }
  detail = QStringLiteral("%1 shortcut letter(s) in '%2'").arg(letters).arg(window->windowTitle());
  if (!shared.isEmpty()) {
    detail += QStringLiteral(", shared: ") + shared.join(QStringLiteral("; "));
    return false;
  }
  return true;
}

// No visible plain-text label of `window` shows its shortcut marker as text
// (mitcad#4886: "&Width and height:" of a form row whose field is a layout,
// which gets no buddy): a label with a mnemonic and no buddy draws its &.
// `detail` counts the labels or names the ones that show it.
bool ampersandsHidden(QWidget* window, QString& detail) {
  if (window == nullptr) {
    detail = QStringLiteral("no window");
    return false;
  }
  int labels = 0;
  QStringList shown;
  for (QLabel* label : window->findChildren<QLabel*>()) {
    if (!label->isVisible() || label->textFormat() == Qt::RichText ||
        (label->textFormat() == Qt::AutoText && Qt::mightBeRichText(label->text()))) {
      continue;
    }
    ++labels;
    if (label->buddy() == nullptr && !QKeySequence::mnemonic(label->text()).isEmpty()) {
      shown.append(QStringLiteral("'%1'").arg(label->text()));
    }
  }
  detail = QStringLiteral("%1 label(s) in '%2'").arg(labels).arg(window->windowTitle());
  if (!shown.isEmpty()) {
    detail += QStringLiteral(", & shown: ") + shown.join(QStringLiteral("; "));
    return false;
  }
  return true;
}

} // namespace

bool TestDriver::runWindowFitStep(const QString& name, const QStringList& a, int line) {
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("expect-window-place")) {
    // expect-window-place <x> <y> <w> <h>: the kept place restored
    // (mitcad#1710), as window-move and window-resize give it.
    int x = 0;
    int y = 0;
    int width = 0;
    int height = 0;
    if (mac::test::active() || !toInt(a.at(0), x) || !toInt(a.at(1), y) || !toInt(a.at(2), width) ||
        !toInt(a.at(3), height) || width < 1 || height < 1) {
      fail(line, QStringLiteral("expect-window-place <x> <y> <w> <h> requires a Qt main window"));
      return true;
    }
    whenReady([this, x, y, width, height] {
      const QWidget* top = topWindow();
      if (top == nullptr || !top->isVisible() || top->screen() == nullptr) {
        m_waitDetail = QStringLiteral("no shown main window");
        return false;
      }
      const QRect available = top->screen()->availableGeometry();
      const QPoint at = top->frameGeometry().topLeft() - available.topLeft();
      m_waitDetail = QStringLiteral("frame at %1, %2 from the available area's top left, its own area %3x%4")
                         .arg(at.x()).arg(at.y()).arg(top->width()).arg(top->height());
      const bool placed = std::abs(at.x() - x) <= 1 && std::abs(at.y() - y) <= 1 && std::abs(top->width() - width) <= 1 &&
                          std::abs(top->height() - height) <= 1;
      if (placed) {
        qInfo().noquote() << QStringLiteral("TestDriver: window place: %1").arg(m_waitDetail);
      }
      return placed;
    }, 6, QStringLiteral("the main window is not at %1, %2 with the size %3x%4").arg(x).arg(y).arg(width).arg(height));
    return true;
  }
  if (name == QLatin1String("expect-window-on-screen")) {
    if (mac::test::active()) {
      fail(line, QStringLiteral("expect-window-on-screen requires a Qt main window"));
      return true;
    }
    whenReady([this] {
      const QWidget* top = topWindow();
      const QScreen* primary = QGuiApplication::primaryScreen();
      if (top == nullptr || !top->isVisible() || primary == nullptr) {
        m_waitDetail = QStringLiteral("no shown main window");
        return false;
      }
      const QRect available = primary->availableGeometry();
      const QRect frame = top->frameGeometry();
      m_waitDetail = QStringLiteral("frame %1,%2 %3x%4 in the primary screen's available %5,%6 %7x%8")
                         .arg(frame.x()).arg(frame.y()).arg(frame.width()).arg(frame.height())
                         .arg(available.x()).arg(available.y()).arg(available.width()).arg(available.height());
      const bool inside = available.contains(frame);
      if (inside) {
        qInfo().noquote() << QStringLiteral("TestDriver: window on screen: %1").arg(m_waitDetail);
      }
      return inside;
    }, 6, QStringLiteral("the main window is not wholly within the primary screen's available area"));
    return true;
  }
  if (name == QLatin1String("expect-window-covers-screen")) {
    // A restored full screen (mitcad#3392): the window and its own area are
    // its screen's whole area, within a pixel (a scaled screen's logical
    // size is rounded). `available`: a restored maximized window
    // (mitcad#3503), covering its screen's available area.
    const bool available = !a.isEmpty();
    if (mac::test::active() || (available && a.at(0) != QLatin1String("available"))) {
      fail(line, QStringLiteral("expect-window-covers-screen [available] requires a Qt main window"));
      return true;
    }
    whenReady([this, available] {
      const QWidget* top = topWindow();
      const QScreen* screen = top != nullptr ? top->screen() : nullptr;
      if (top == nullptr || !top->isVisible() || screen == nullptr) {
        m_waitDetail = QStringLiteral("no shown main window");
        return false;
      }
      const auto text = [](const QRect& rect) {
        return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
      };
      const auto sameWithinPixel = [](const QRect& a, const QRect& b) {
        return std::abs(a.left() - b.left()) <= 1 && std::abs(a.top() - b.top()) <= 1 &&
               std::abs(a.right() - b.right()) <= 1 && std::abs(a.bottom() - b.bottom()) <= 1;
      };
      // A maximized window's own area: the area's sides and bottom within a
      // pixel, its top at most a quarter of the area's height lower (the
      // title bar above it, a menu bar on some systems).
      const auto fillsBelowTitle = [](const QRect& inner, const QRect& area) {
        return std::abs(inner.left() - area.left()) <= 1 && std::abs(inner.right() - area.right()) <= 1 &&
               std::abs(inner.bottom() - area.bottom()) <= 1 && inner.top() >= area.top() - 1 &&
               inner.top() <= area.top() + area.height() / 4;
      };
      const QRect whole = available ? screen->availableGeometry() : screen->geometry();
      const QRect frame = top->frameGeometry();
      const QRect own = top->geometry();
      const QString state = top->isFullScreen() ? QStringLiteral("full screen")
                            : top->isMaximized() ? QStringLiteral("maximized")
                                                 : QStringLiteral("normal");
      m_waitDetail = QStringLiteral("%1, frame %2, its own area %3 on the screen's %4 %5")
                         .arg(state, text(frame), text(own),
                              available ? QStringLiteral("available area") : QStringLiteral("whole area"), text(whole));
      bool covers = available ? (top->isMaximized() && !top->isFullScreen() && fillsBelowTitle(own, whole))
                              : (top->isFullScreen() && sameWithinPixel(own, whole));
      // On Windows the frame as the system has it: Qt's frameGeometry() of a
      // full-screen window there keeps the framed style's margins less its
      // invisible resize borders (win::nativeWindowRects), so it is checked
      // by the window's own and client rectangles against its monitor's, in
      // the system's pixels (no scale rounding). A maximized window is the
      // system's zoomed one: its client area fills the monitor's work area
      // below the title bar, and its whole rectangle reaches past the work
      // area by the same invisible border on the sides and the bottom (none
      // where the system draws none). Elsewhere Qt's frame.
      QRect nativeFrame;
      QRect nativeClient;
      QRect nativeMonitor;
      QRect nativeWork;
      if (win::nativeWindowRects(top, nativeFrame, nativeClient, nativeMonitor, nativeWork)) {
        const bool zoomed = win::windowZoomed(top);
        m_waitDetail += QStringLiteral("; the system's window %1%2, its client area %3 on the monitor %4, work area %5")
                            .arg(text(nativeFrame), available ? (zoomed ? QStringLiteral(" (zoomed)")
                                                                        : QStringLiteral(" (not zoomed)"))
                                                              : QString(),
                                 text(nativeClient), text(nativeMonitor), text(nativeWork));
        if (available) {
          const int left = nativeWork.left() - nativeFrame.left();
          const int right = nativeFrame.right() - nativeWork.right();
          const int bottom = nativeFrame.bottom() - nativeWork.bottom();
          covers = covers && zoomed && fillsBelowTitle(nativeClient, nativeWork) && left >= 0 &&
                   std::abs(left - right) <= 1 && std::abs(left - bottom) <= 1 &&
                   nativeFrame.top() <= nativeWork.top();
        } else {
          covers = covers && sameWithinPixel(nativeFrame, nativeMonitor) && sameWithinPixel(nativeClient, nativeMonitor);
        }
      } else {
        covers = covers && sameWithinPixel(frame, whole);
      }
      if (covers) {
        qInfo().noquote() << QStringLiteral("TestDriver: window covers its screen: %1").arg(m_waitDetail);
      }
      return covers;
    }, 6, available ? QStringLiteral("the main window does not cover its screen's available area exactly maximized")
                    : QStringLiteral("the main window does not cover its screen exactly in full screen"));
    return true;
  }
  if (name == QLatin1String("fit-main-frame") || name == QLatin1String("expect-main-frame")) {
    int width = 0;
    int height = 0;
    // `least`: raise each dimension to the window's own minimum where its
    // layout needs more room (including the platform's bars).
    const bool least = a.size() > 2 && a.at(2) == QLatin1String("least");
    if (mac::test::active() || !m_main || !toInt(a.at(0), width) || !toInt(a.at(1), height) ||
        width < 300 || height < 200 || width > 10000 || height > 10000 || (a.size() > 2 && !least)) {
      fail(line, QStringLiteral("%1 <w> <h> [least] requires a Qt main window and a frame of at least 300x200")
                     .arg(name));
      return true;
    }
    // The frame asked for, with the window's frame margins and minimum.
    const auto wanted = [width, height, least](const QWidget* top) {
      if (!least) {
        return QSize(width, height);
      }
      const QSize margins = top->frameGeometry().size() - top->size();
      const QSize lowest = top->minimumSizeHint().expandedTo(top->minimumSize()) + margins;
      return QSize(width, height).expandedTo(lowest);
    };
    // The screen's own available area, logical: on a real desktop the window
    // server may keep a window's frame within it, below the window's minimum.
    const auto screenRoom = [](const QWidget* top) {
      const QScreen* screen = top->screen();
      const QSize room = screen != nullptr ? screen->availableGeometry().size() : QSize();
      return QStringLiteral("screen available %1x%2").arg(room.width()).arg(room.height());
    };
    if (name == QLatin1String("fit-main-frame")) {
      // A process-local available-frame scenario: use this window's real
      // titlebar/border size, without changing the display or user settings.
      // Layouts still pending (the Docked top bar's panel after the last
      // resize) count in the window's minimum that `least` reads.
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
      QWidget* top = topWindow();
      const QSize frame = top->frameGeometry().size() - top->size();
      const QSize asked = wanted(top);
      qInfo().noquote() << QStringLiteral("TestDriver: fit-main-frame: frame %1x%2 asked, window minimum %3x%4, "
                                          "frame margins %5x%6, %7")
                               .arg(asked.width()).arg(asked.height())
                               .arg(top->minimumSizeHint().expandedTo(top->minimumSize()).width())
                               .arg(top->minimumSizeHint().expandedTo(top->minimumSize()).height())
                               .arg(frame.width()).arg(frame.height()).arg(screenRoom(top));
      top->resize(asked - frame);
      m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
    } else {
      whenReady([this, wanted, screenRoom] {
        const QWidget* top = topWindow();
        if (top == nullptr) return false;
        const QSize available = wanted(top);
        const QSize frame = top->frameGeometry().size();
        m_waitDetail = QStringLiteral("actual frame %1x%2, client %3x%4, minimum %5x%6, available %7x%8, %9")
            .arg(frame.width()).arg(frame.height()).arg(top->width()).arg(top->height())
            .arg(top->minimumSizeHint().width()).arg(top->minimumSizeHint().height())
            .arg(available.width()).arg(available.height()).arg(screenRoom(top));
        qInfo().noquote() << QStringLiteral("Compact main frame: %1").arg(m_waitDetail);
        return frame.width() <= available.width() && frame.height() <= available.height();
      }, 6, QStringLiteral("the main window does not fit the requested available frame"));
    }
    return true;
  }
  if (name == QLatin1String("expect-dialog-fits")) {
    QSize most;
    int width = 0;
    int height = 0;
    if (a.size() == 1 || (a.size() == 2 && (!toInt(a.at(0), width) || !toInt(a.at(1), height)))) {
      fail(line, QStringLiteral("expect-dialog-fits [<width> <height>]"));
      return true;
    }
    if (a.size() == 2) {
      most = QSize(width, height);
    }
    whenReady([this, most] {
      QString detail;
      const bool fits = dialogFits(targetWindow(), most, detail);
      m_waitDetail = detail;
      if (fits) {
        qDebug().noquote() << QStringLiteral("TestDriver: dialog fits: %1").arg(detail);
      }
      return fits;
    }, 6, QStringLiteral("the dialog is not within the screen with its buttons visible"));
    return true;
  }
  if (name == QLatin1String("expect-widget-whole")) {
    const QString widgetName = a.at(0);
    whenReady([this, widgetName] {
      QString detail;
      const bool whole = widgetWhole(targetWindow(), widgetName, detail);
      m_waitDetail = detail;
      if (whole) {
        qInfo().noquote() << QStringLiteral("TestDriver: widget whole: %1").arg(detail);
      }
      return whole;
    }, 6, QStringLiteral("the widget is not shown whole"));
    return true;
  }
  if (name == QLatin1String("expect-texts-whole")) {
    const QString widgetName = a.isEmpty() ? QString() : a.at(0);
    whenReady([this, widgetName] {
      QString detail;
      const bool whole = textsWhole(targetWindow(), widgetName, detail);
      m_waitDetail = detail;
      if (whole) {
        qInfo().noquote() << QStringLiteral("TestDriver: texts whole: %1").arg(detail);
      }
      return whole;
    }, 6, QStringLiteral("a text is cut"));
    return true;
  }
  if (name == QLatin1String("expect-mnemonics-unique")) {
    whenReady([this] {
      QString detail;
      const bool unique = mnemonicsUnique(targetWindow(), detail);
      m_waitDetail = detail;
      if (unique) {
        qInfo().noquote() << QStringLiteral("TestDriver: mnemonics unique: %1").arg(detail);
      }
      return unique;
    }, 6, QStringLiteral("two labels or buttons share a shortcut letter"));
    return true;
  }
  if (name == QLatin1String("expect-ampersands-hidden")) {
    whenReady([this] {
      QString detail;
      const bool hidden = ampersandsHidden(targetWindow(), detail);
      m_waitDetail = detail;
      if (hidden) {
        qInfo().noquote() << QStringLiteral("TestDriver: ampersands hidden: %1").arg(detail);
      }
      return hidden;
    }, 6, QStringLiteral("a label shows its & as text"));
    return true;
  }
  if (name == QLatin1String("native-card-width") || name == QLatin1String("expect-native-card-width") ||
      name == QLatin1String("expect-native-name-fits") || name == QLatin1String("native-screen-limit") ||
      name == QLatin1String("expect-native-window-fits") || name == QLatin1String("native-column-split") ||
      name == QLatin1String("expect-native-card-height")) {
    if (!mac::test::active()) {
      fail(line, QStringLiteral("'%1' requires the native macOS UI").arg(name));
      return true;
    }
  } else {
    return false;
  }
  if (name == QLatin1String("native-column-split")) {
    // native-column-split <handle> <height of the card above>|reset
    int height = -1;
    if (a.at(1) != QLatin1String("reset") && (!toInt(a.at(1), height) || height < 1 || height > 10000)) {
      fail(line, QStringLiteral("native-column-split <handle> <height 1..10000>|reset"));
      return true;
    }
    const QString handle = a.at(0);
    queue([this, handle, height, line] {
      QString error;
      if (!mac::test::dragColumnSplit(handle, height, error)) {
        fail(line, error);
      }
    });
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else if (name == QLatin1String("expect-native-card-height")) {
    // expect-native-card-height <card> <minimum> [maximum] | <card> bottom
    int minimum = -1;
    int maximum = 0;
    if (a.at(1) != QLatin1String("bottom") &&
        (!toInt(a.at(1), minimum) || minimum < 0 || (a.size() > 2 && !toInt(a.at(2), maximum)))) {
      fail(line, QStringLiteral("expect-native-card-height <card> <minimum> [maximum] | <card> bottom"));
      return true;
    }
    if (a.size() < 3) {
      maximum = minimum;
    }
    const QString card = a.at(0);
    whenReady([this, card, minimum, maximum] {
      QString detail;
      const bool ok = mac::test::cardHeight(card, minimum, maximum, detail);
      m_waitDetail = detail;
      if (ok) {
        qInfo().noquote() << QStringLiteral("TestDriver: %1").arg(detail);
      }
      return ok;
    }, 6, QStringLiteral("native card '%1' is not %2").arg(card, a.mid(1).join(QLatin1Char(' '))));
  } else if (name == QLatin1String("native-card-width")) {
    int width = 0;
    if (!toInt(a.at(1), width) || width < 1 || width > 10000) {
      fail(line, QStringLiteral("native-card-width <card> <width 1..10000>"));
      return true;
    }
    const QString card = a.at(0);
    queue([this, card, width, line] {
      QString error;
      if (!mac::test::dragCardWidth(card, width, error)) {
        fail(line, error);
      }
    });
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else if (name == QLatin1String("expect-native-card-width")) {
    int minimum = 0;
    int maximum = 0;
    if (!toInt(a.at(1), minimum) || (a.size() > 2 && !toInt(a.at(2), maximum))) {
      fail(line, QStringLiteral("expect-native-card-width <card> <minimum> [maximum]"));
      return true;
    }
    if (a.size() < 3) {
      maximum = minimum;
    }
    const QString card = a.at(0);
    whenReady([this, card, minimum, maximum] {
      QString detail;
      const bool ok = mac::test::cardWidth(card, minimum, maximum, detail);
      m_waitDetail = detail;
      return ok;
    }, 6, QStringLiteral("native card '%1' is not %2..%3 points wide").arg(card).arg(minimum).arg(maximum));
  } else if (name == QLatin1String("expect-native-name-fits")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return true;
    }
    if (a.at(1) != QLatin1String("true") && a.at(1) != QLatin1String("false")) {
      fail(line, QStringLiteral("expect-native-name-fits <regex> true|false"));
      return true;
    }
    const bool expected = a.at(1) == QLatin1String("true");
    whenReady([this, re, expected] {
      QString detail;
      const bool ok = mac::test::nameFits(re, expected, detail);
      m_waitDetail = detail;
      return ok;
    }, 6, QStringLiteral("native text '%1' is not %2").arg(a.at(0), expected ? QStringLiteral("shown whole")
                                                                                 : QStringLiteral("elided")));
  } else if (name == QLatin1String("native-screen-limit")) {
    int width = 0;
    int height = 0;
    if (!toInt(a.at(0), width) || !toInt(a.at(1), height)) {
      fail(line, QStringLiteral("native-screen-limit <width> <height> (0 0: none)"));
      return true;
    }
    QString error;
    if (!mac::test::setScreenLimit(width, height, error)) {
      fail(line, error);
    }
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else {
    QRegularExpression re;
    if (!regex(a.at(0), re)) {
      return true;
    }
    whenReady([this, re] {
      QString detail;
      const bool ok = mac::test::windowFits(re, detail);
      m_waitDetail = detail;
      return ok;
    }, 6, QStringLiteral("native window '%1' is not within the screen with its buttons visible").arg(a.at(0)));
  }
  return true;
}

// This file's steps (mitcad#2173): their specs, run by its run function before the others.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    // Card widths and windows within the screen (mitcad#818, TestDriverWindowFit.cpp).
    {"expect-dialog-fits", 0, 2, TestDriver::kIdle},
    {"fit-main-frame", 2, 3, TestDriver::kInputOfMain},
    {"expect-main-frame", 2, 3, TestDriver::kIdle},
    {"expect-widget-whole", 1, 1, TestDriver::kIdle},
    {"expect-native-card-width", 2, 3, TestDriver::kIdle},
    {"expect-native-name-fits", 2, 2, TestDriver::kIdle},
    {"expect-native-window-fits", 1, 1, TestDriver::kIdle},
    // A design window's kept place (mitcad#1710, TestDriverWindowFit.cpp).
    {"expect-window-place", 4, 4, TestDriver::kIdle},
    {"expect-window-on-screen", 0, 0, TestDriver::kIdle},
    {"expect-native-card-height", 2, 3, TestDriver::kIdle},
    // Every text of a dialog or a panel shown whole (mitcad#2851, TestDriverWindowFit.cpp).
    {"expect-texts-whole", 0, 1, TestDriver::kIdle},
    // Each shortcut letter of a dialog on one label or button (mitcad#3068, TestDriverWindowFit.cpp).
    {"expect-mnemonics-unique", 0, 0, TestDriver::kIdle},
    // A restored full screen covering its screen (mitcad#3392), `available` a
    // maximized window its available area (mitcad#3503, TestDriverWindowFit.cpp).
    {"expect-window-covers-screen", 0, 1, TestDriver::kIdle},
    // No label of a dialog showing its & as text (mitcad#4886, TestDriverWindowFit.cpp).
    {"expect-ampersands-hidden", 0, 0, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kWindowFitSteps{
    kStepSpecs, std::size(kStepSpecs), nullptr};

} // namespace mitcad
