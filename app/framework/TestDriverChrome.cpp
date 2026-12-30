// SPDX-License-Identifier: MIT
#include "TestDriver.hpp"

#include <algorithm>
#include <cmath>
#include <memory>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QAction>
#include <QAccessible>
#include <QComboBox>
#include <QApplication>
#include <QDebug>
#include <QFontInfo>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPointer>
#include <QProcess>
#include <QRegularExpression>
#include <QRegion>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QStyle>
#include <QStyleFactory>
#include <QStringList>
#include <QToolBar>
#include <QToolButton>
#include <QTabBar>

#include "AccessibleTree.hpp"
#include "ChromeStyle.hpp"
#include "CommandPanel.hpp"
#include "IconSizeStyle.hpp"
#include "Ribbon.hpp"
#include "TestDriverSupport.hpp"
#include "TestSync.hpp"
#include "TitleBar.hpp"
#include "UiSizes.hpp"
#include "platform/MacAccessibility.hpp"

namespace mitcad {

void TestDriver::testRibbonLabels(const QStringList& labels) {
  whenReady([this, labels] {
    // `tr:<English name>`: the catalogue's own word for the tab, so that a
    // later translation does not break the script (mitcad#7166). A name the
    // catalogue does not translate fails.
    QStringList expected;
    for (const QString& label : labels) {
      if (!label.startsWith(QLatin1String("tr:"))) {
        expected << label;
        continue;
      }
      const QString english = label.mid(3);
      const QString word = QCoreApplication::translate("RibbonName", english.toUtf8().constData());
      if (word.isEmpty() || word == english) {
        m_waitDetail = QStringLiteral("the catalogue has no translation of the tab '%1'").arg(english);
        return false;
      }
      expected << word;
    }
    auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    QTabBar* tabs = ribbon ? ribbon->tabBar() : nullptr;
    // The failing line names the tab that differs (mitcad#5123: a catalogue
    // that renamed a tab failed with no word of which one).
    if (tabs == nullptr) {
      m_waitDetail = QStringLiteral("no ribbon tab bar");
      return false;
    }
    if (tabs->count() != expected.size()) {
      QStringList shown;
      for (int i = 0; i < tabs->count(); ++i) shown << tabs->tabText(i);
      m_waitDetail = QStringLiteral("%1 tabs, expected %2: %3")
                         .arg(tabs->count()).arg(expected.size()).arg(shown.join(QStringLiteral(", ")));
      return false;
    }
    QAccessibleInterface* accessible = QAccessible::queryAccessibleInterface(tabs);
    for (int i = 0; i < tabs->count(); ++i) {
      if (tabs->tabText(i) != expected.at(i)) {
        m_waitDetail = QStringLiteral("tab %1 is '%2', expected '%3'").arg(i).arg(tabs->tabText(i), expected.at(i));
        return false;
      }
      QAccessibleInterface* tab = accessible ? accessible->child(i) : nullptr;
      if (tab == nullptr || tab->text(QAccessible::Name) != expected.at(i)) {
        m_waitDetail = QStringLiteral("tab %1's accessible name is '%2', expected '%3'")
                           .arg(i)
                           .arg(tab != nullptr ? tab->text(QAccessible::Name) : QStringLiteral("missing"), expected.at(i));
        return false;
      }
    }
    for (QToolButton* button : ribbon->findChildren<QToolButton*>()) {
      if (!button->objectName().startsWith(QLatin1String("ribbonMenu_"))) continue;
      // These captions are ordinary words (Create, Sheet Parts, ...), not
      // file formats or user names. Check the actual text used by painting.
      // An acronym that is the group's name (CNC, mitcad#1013) is written
      // in capitals as a word is, not shouted: the allowed ones are listed
      // here, in English and as the interface language shows them (the
      // pseudo-language's too), so that no other caption passes in
      // capitals.
      static const char* const captionAcronyms[] = {"CNC"};
      const QString text = button->text();
      QString words = text;
      words.remove(QChar(0x25BE)); // the menu's arrow
      words = words.trimmed();
      bool acronym = false;
      for (const char* name : captionAcronyms) {
        acronym = acronym || words == QLatin1String(name) ||
                  words == QCoreApplication::translate("RibbonName", name);
      }
      // Chinese and Japanese captions can mix acronyms and letters without case.
      // Count a caption as all-caps only when all its letters are uppercase.
      const bool shouting = !acronym && words != words.toLower() &&
          std::none_of(words.cbegin(), words.cend(), [](QChar ch) {
            return ch.isLetter() && !ch.isUpper();
          });
      if (text.isEmpty() || shouting || button->font().capitalization() == QFont::AllUppercase) {
        m_waitDetail = QStringLiteral("all-caps group caption: %1").arg(text);
        return false;
      }
      if (!button->isVisible()) continue;
      if (button->width() < button->sizeHint().width() || button->menu() == nullptr || button->menu()->isEmpty()) {
        m_waitDetail = QStringLiteral("clipped caption or missing group menu: %1 (%2 < %3)")
                           .arg(text).arg(button->width()).arg(button->sizeHint().width());
        return false;
      }
      // Overflow may put a group outside the current viewport, but ordinary
      // horizontal scrolling must be able to expose its entire menu button.
      for (QWidget* parent = button->parentWidget(); parent != nullptr && parent != ribbon; parent = parent->parentWidget()) {
        auto* scroll = qobject_cast<QScrollArea*>(parent);
        if (scroll == nullptr || scroll->objectName() != QLatin1String("ribbonPageScroll")) continue;
        const QRect caption(button->mapTo(scroll->widget(), QPoint()), button->size());
        const int viewport = scroll->viewport()->width();
        QScrollBar* bar = scroll->horizontalScrollBar();
        const QRect reachable(0, 0, viewport + bar->maximum(), scroll->viewport()->height());
        QWidget* wrapper = scroll->parentWidget();
        auto* back = wrapper->findChild<QToolButton*>(QStringLiteral("ribbonScrollLeft"));
        auto* next = wrapper->findChild<QToolButton*>(QStringLiteral("ribbonScrollRight"));
        const auto exposed = [ribbon, wrapper](QToolButton* arrow) {
          if (arrow == nullptr || !arrow->isVisible() || arrow->width() <= 0 || arrow->height() <= 0 ||
              arrow->width() < arrow->sizeHint().width() || arrow->height() < arrow->sizeHint().height()) return false;
          return wrapper->rect().contains(QRect(arrow->mapTo(wrapper, QPoint()), arrow->size())) &&
                 ribbon->rect().contains(QRect(arrow->mapTo(ribbon, QPoint()), arrow->size())) &&
                 QRegion(arrow->rect()).subtracted(arrow->visibleRegion()).isEmpty();
        };
        if (caption.width() > viewport || !reachable.contains(caption) || back == nullptr || next == nullptr ||
            (bar->maximum() > 0 && (!exposed(back) || !exposed(next))) ||
            back->isEnabled() != (bar->value() > bar->minimum()) || next->isEnabled() != (bar->value() < bar->maximum())) {
          const auto metrics = [](const QWidget* widget) {
            if (widget == nullptr) return QStringLiteral("missing");
            QString detail;
            QDebug(&detail).nospace() << widget->objectName() << " rect=" << widget->geometry()
                << " hint=" << widget->sizeHint() << " minimumHint=" << widget->minimumSizeHint()
                << " minimum=" << widget->minimumSize() << " visible=" << widget->isVisible()
                << " enabled=" << widget->isEnabled() << " exposed=" << widget->visibleRegion().boundingRect();
            return detail;
          };
          m_waitDetail = QStringLiteral("ribbon overflow cannot expose %1: caption=%2x%3; wrapper={%4}; "
                                       "scroll={%5}; viewport={%6}; content={%7}; left={%8}; right={%9}; range=%10..%11 value=%12")
              .arg(text).arg(caption.width()).arg(caption.height()).arg(metrics(wrapper), metrics(scroll),
                  metrics(scroll->viewport()), metrics(scroll->widget()), metrics(back), metrics(next))
              .arg(bar->minimum()).arg(bar->maximum()).arg(bar->value());
          return false;
        }
      }
    }
    qInfo() << "Ribbon labels: passed" << expected;
    return true;
  }, 6, QStringLiteral("workspace labels/accessibility, complete captions or reachable group menus differ"));
}

void TestDriver::testRibbonScroll(const QString& expected) {
  whenReady([this, expected] {
    if (TestSync::settling()) {
      m_waitDetail = QStringLiteral("ribbon layout is still settling");
      return false;
    }
    auto* ribbon = m_main ? m_main->findChild<Ribbon*>() : nullptr;
    if (ribbon == nullptr || !ribbon->isVisible()) {
      m_waitDetail = QStringLiteral("no visible ribbon");
      return false;
    }
    // Each stacked Classic page owns an arrow pair with the same names.
    // Resolve the shown scroll area first, including its hidden arrows.
    QScrollArea* scroll = nullptr;
    for (QScrollArea* candidate : ribbon->findChildren<QScrollArea*>(QStringLiteral("ribbonPageScroll"))) {
      if (!candidate->isVisible()) continue;
      if (scroll != nullptr) {
        m_waitDetail = QStringLiteral("more than one Classic ribbon page is visible");
        return false;
      }
      scroll = candidate;
    }
    if (scroll == nullptr || scroll->widget() == nullptr || scroll->viewport()->width() <= 0) {
      m_waitDetail = QStringLiteral("no visible Classic ribbon scroll area with content");
      return false;
    }
    QWidget* wrapper = scroll->parentWidget();
    if (wrapper == nullptr || !wrapper->isVisible()) {
      m_waitDetail = QStringLiteral("the shown Classic scroll area has no visible wrapper");
      return false;
    }
    const auto left = wrapper->findChildren<QToolButton*>(QStringLiteral("ribbonScrollLeft"), Qt::FindDirectChildrenOnly);
    const auto right = wrapper->findChildren<QToolButton*>(QStringLiteral("ribbonScrollRight"), Qt::FindDirectChildrenOnly);
    if (left.size() != 1 || right.size() != 1) {
      m_waitDetail = QStringLiteral("the shown Classic page has %1 left and %2 right arrows")
                         .arg(left.size()).arg(right.size());
      return false;
    }
    QToolButton* back = left.first();
    QToolButton* next = right.first();
    QScrollBar* bar = scroll->horizontalScrollBar();
    const auto metrics = [](const QWidget* widget) {
      QString detail;
      QDebug(&detail).nospace() << widget->geometry() << " hint=" << widget->sizeHint()
          << " hidden=" << widget->isHidden() << " visible=" << widget->isVisible()
          << " enabled=" << widget->isEnabled() << " exposed=" << widget->visibleRegion().boundingRect();
      return detail;
    };
    m_waitDetail = QStringLiteral("tab=%1 expected=%2 range=%3..%4 value=%5 viewport=%6 content=%7; left={%8}; right={%9}")
                       .arg(ribbon->currentTab(), expected).arg(bar->minimum()).arg(bar->maximum()).arg(bar->value())
                       .arg(scroll->viewport()->width()).arg(scroll->widget()->width()).arg(metrics(back), metrics(next));
    const auto accessible = [](QToolButton* arrow) {
      QAccessibleInterface* accessibility = QAccessible::queryAccessibleInterface(arrow);
      return !arrow->text().isEmpty() && arrow->accessibleName() == arrow->text() &&
             arrow->toolTip() == arrow->text() && accessibility != nullptr &&
             accessibility->text(QAccessible::Name) == arrow->text() && arrow->focusPolicy() == Qt::StrongFocus;
    };
    if (!accessible(back) || !accessible(next) || back->text() == next->text() ||
        back->isEnabled() != (bar->value() > bar->minimum()) ||
        next->isEnabled() != (bar->value() < bar->maximum())) return false;
    if (expected == QLatin1String("none")) {
      if (bar->minimum() != 0 || bar->maximum() != 0 || bar->value() != 0 ||
          !back->isHidden() || !next->isHidden() || back->isEnabled() || next->isEnabled()) return false;
    } else {
      const auto exposed = [ribbon, wrapper](QToolButton* arrow) {
        return arrow->isVisible() && arrow->width() > 0 && arrow->height() > 0 &&
               arrow->width() >= arrow->sizeHint().width() && arrow->height() >= arrow->sizeHint().height() &&
               wrapper->rect().contains(QRect(arrow->mapTo(wrapper, QPoint()), arrow->size())) &&
               ribbon->rect().contains(QRect(arrow->mapTo(ribbon, QPoint()), arrow->size())) &&
               QRegion(arrow->rect()).subtracted(arrow->visibleRegion()).isEmpty();
      };
      if (bar->maximum() <= bar->minimum() || !exposed(back) || !exposed(next)) return false;
      if (expected == QLatin1String("start") ? bar->value() != bar->minimum() : bar->value() <= bar->minimum()) {
        return false;
      }
    }
    qInfo().noquote() << QStringLiteral("Ribbon scroll: passed %1 (%2), range %3..%4 value %5")
                            .arg(expected, ribbon->currentTab()).arg(bar->minimum()).arg(bar->maximum()).arg(bar->value());
    return true;
  }, 6, QStringLiteral("the shown Classic ribbon's scroll state, arrows or accessibility differ"));
}

void TestDriver::testDesignChrome() {
  whenReady([this] {
    QWidget* main = m_main.data();
    QWidget* top = topWindow();
    QWidget* view = viewer();
    auto* ribbon = main != nullptr ? main->findChild<Ribbon*>() : nullptr;
    if (main == nullptr || top == nullptr || view == nullptr || ribbon == nullptr) {
      m_waitDetail = QStringLiteral("no design window, view or ribbon");
      return false;
    }
    const bool docked = chromeStyle() == ChromeStyle::Docked;
    // In the top-level window's coordinates, as the log's places are.
    const auto place = [top](const QWidget* widget) { return QRect(widget->mapTo(top, QPoint(0, 0)), widget->size()); };
    const auto text = [](const QRect& r) {
      return QStringLiteral("%1,%2 %3x%4").arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
    };
    // Shown, not empty, inside the window and not all covered.
    const auto shown = [top, &place](const QWidget* widget) {
      return widget != nullptr && widget->isVisible() && !widget->size().isEmpty() &&
             top->rect().contains(place(widget)) && !widget->visibleRegion().isEmpty();
    };
    QWidget* holder = docked ? main->findChild<QToolBar*>(QStringLiteral("ribbonToolbar"), Qt::FindDirectChildrenOnly)
                             : static_cast<QWidget*>(ribbon);
    QWidget* browser = main->findChild<QWidget*>(QStringLiteral("browserDock"));
    QWidget* navigation = main->findChild<QWidget*>(QStringLiteral("navigationBarButtons"));
    QStringList missing;
    if (!shown(holder) || !ribbon->isVisible() || (!docked && ribbon->groupCards().empty())) {
      missing << QStringLiteral("the ribbon");
    } else if (docked && place(view).top() <= place(holder).bottom()) {
      missing << QStringLiteral("the view below the ribbon (view top %1, ribbon bottom %2)")
                     .arg(place(view).top())
                     .arg(place(holder).bottom());
    }
    if (!shown(browser)) {
      missing << QStringLiteral("the Browser");
    }
    if (!shown(navigation)) {
      missing << QStringLiteral("the navigation bar");
    }
    if (!view->isVisible() || view->size().isEmpty()) {
      missing << QStringLiteral("the view");
    }
    if (!missing.isEmpty()) {
      m_waitDetail = QStringLiteral("not shown: %1").arg(missing.join(QStringLiteral(", ")));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Design chrome: %1, ribbon %2, view %3, browser %4, navigation bar %5")
                             .arg(docked ? QStringLiteral("docked") : QStringLiteral("floating"), text(place(holder)),
                                  text(place(view)), text(place(browser)), text(place(navigation)));
    return true;
  }, 6, QStringLiteral("the design in front does not show its ribbon, Browser and navigation bar"));
}

void TestDriver::testInterfaceSize(double ratio) {
  whenReady([this, ratio] {
    QWidget* main = m_main.data();
    QWidget* top = topWindow();
    QWidget* view = viewer();
    auto* ribbon = main != nullptr ? main->findChild<Ribbon*>() : nullptr;
    if (main == nullptr || top == nullptr || view == nullptr || ribbon == nullptr) {
      m_waitDetail = QStringLiteral("no design window, view or ribbon");
      return false;
    }
    const auto sameRatio = [](double a, double b) { return std::abs(a - b) < 0.01; };
    // The window and the 3D view draw at the ratio the Interface size gives
    // (0: any ratio, mitcad#1556).
    if (ratio > 0.0 &&
        (!sameRatio(top->devicePixelRatioF(), ratio) || !sameRatio(view->devicePixelRatioF(), ratio))) {
      m_waitDetail = QStringLiteral("device pixel ratio %1 (view %2), expected %3")
                         .arg(top->devicePixelRatioF())
                         .arg(view->devicePixelRatioF())
                         .arg(ratio);
      return false;
    }
    // The window within the screen's logical area.
    const QScreen* screen = top->screen();
    if (screen == nullptr || !screen->availableGeometry().contains(top->frameGeometry())) {
      QString detail;
      QDebug(&detail).nospace() << "window " << top->frameGeometry() << " outside the screen's "
                                << (screen != nullptr ? screen->availableGeometry() : QRect());
      m_waitDetail = detail;
      return false;
    }
    // In the top-level window's coordinates.
    const auto place = [top](const QWidget* widget) { return QRect(widget->mapTo(top, QPoint(0, 0)), widget->size()); };
    const auto text = [](const QRect& r) {
      return QStringLiteral("%1,%2 %3x%4").arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
    };
    // Shown, not empty and inside the window.
    const auto shown = [top, &place](const QWidget* widget) {
      return widget != nullptr && widget->isVisible() && !widget->size().isEmpty() &&
             top->rect().contains(place(widget)) && !widget->visibleRegion().isEmpty();
    };
    // Shown and nothing of it cut off by its parents or covered.
    const auto whole = [&shown](const QWidget* widget) {
      return shown(widget) && QRegion(widget->rect()).subtracted(widget->visibleRegion()).isEmpty();
    };
    const bool docked = chromeStyle() == ChromeStyle::Docked;

    // The ribbon: its tabs shown, every group's caption complete, every
    // button at least as large as its icon.
    QWidget* holder = docked ? main->findChild<QToolBar*>(QStringLiteral("ribbonToolbar"), Qt::FindDirectChildrenOnly)
                             : static_cast<QWidget*>(ribbon);
    if (!shown(holder) || !ribbon->isVisible() || (!docked && ribbon->groupCards().empty()) ||
        !shown(ribbon->tabBar())) {
      m_waitDetail = QStringLiteral("the ribbon or its tabs not shown whole");
      return false;
    }
    int captions = 0;
    int buttons = 0;
    for (QToolButton* button : ribbon->findChildren<QToolButton*>()) {
      // The overflow's scroll arrows are drawn smaller than an icon.
      if (!button->isVisible() || button->objectName().startsWith(QLatin1String("ribbonScroll"))) continue;
      if (button->objectName().startsWith(QLatin1String("ribbonMenu_"))) {
        if (button->width() < button->sizeHint().width()) {
          m_waitDetail = QStringLiteral("clipped ribbon caption %1 (%2 < %3)")
                             .arg(button->text())
                             .arg(button->width())
                             .arg(button->sizeHint().width());
          return false;
        }
        ++captions;
      } else if (!button->icon().isNull() && button->toolButtonStyle() != Qt::ToolButtonTextOnly) {
        if (button->height() < button->iconSize().height() || button->width() < button->iconSize().width()) {
          m_waitDetail = QStringLiteral("ribbon button %1 smaller than its icon (%2x%3 < %4x%5)")
                             .arg(button->objectName())
                             .arg(button->width())
                             .arg(button->height())
                             .arg(button->iconSize().width())
                             .arg(button->iconSize().height());
          return false;
        }
        ++buttons;
      }
    }
    if (captions == 0) {
      m_waitDetail = QStringLiteral("no ribbon group caption shown");
      return false;
    }

    // The Browser: shown in the window, its first row as high as its icon.
    QWidget* browser = main->findChild<QWidget*>(QStringLiteral("browserDock"));
    auto* tree = main->findChild<QAbstractItemView*>(QStringLiteral("modelBrowserTree"));
    if (!shown(browser) || tree == nullptr || !shown(tree) || tree->model() == nullptr ||
        tree->model()->rowCount(tree->rootIndex()) == 0) {
      m_waitDetail = QStringLiteral("the Browser or its rows not shown");
      return false;
    }
    const QRect row = tree->visualRect(tree->model()->index(0, 0, tree->rootIndex()));
    const int iconHeight = tree->iconSize().isValid() ? tree->iconSize().height() : 0;
    if (row.height() < iconHeight || !tree->viewport()->rect().contains(row.topLeft())) {
      m_waitDetail = QStringLiteral("the Browser's first row %1 high, its icons %2").arg(row.height()).arg(iconHeight);
      return false;
    }

    // The command panel: in the window, OK (or Close) whole with its text,
    // every field at least as high as its text needs.
    QWidget* panel = nullptr;
    for (QWidget* candidate : main->findChildren<QWidget*>(QStringLiteral("commandPanel"))) {
      if (candidate->isVisible()) panel = candidate;
    }
    // A panel longer than its card scrolls in its page's scroll area (Text
    // size 200 % in a 1024 x 768 window): the view it shows through is
    // inside the window, not the whole panel.
    const QWidget* panelView = panel;
    if (panel != nullptr && panel->parentWidget() != nullptr) {
      const auto* area = qobject_cast<const QAbstractScrollArea*>(panel->parentWidget()->parentWidget());
      if (area != nullptr && area->viewport() == panel->parentWidget()) {
        panelView = area;
      }
    }
    // The view inside the window and the panel's own region not covered.
    // Not the view's own region: a frameless area (the Docked layout's) is
    // covered whole by its viewport and the viewport by the panel, so their
    // own visible regions are empty although the panel shows (mitcad#1574).
    const bool viewInWindow = panelView != nullptr && panelView->isVisible() && !panelView->size().isEmpty() &&
                              top->rect().contains(place(panelView));
    if (!viewInWindow || panel->visibleRegion().isEmpty()) {
      if (panel == nullptr) {
        m_waitDetail = QStringLiteral("no command panel shown");
      } else {
        // Which of the conditions failed, with the places (mitcad#1574).
        m_waitDetail = QStringLiteral("no command panel shown (view %1 %2, visible %3, region %4, in %5x%6; panel "
                                      "%7, region %8)")
                           .arg(QString::fromLatin1(panelView->metaObject()->className()))
                           .arg(text(place(panelView)))
                           .arg(panelView->isVisible() ? QStringLiteral("yes") : QStringLiteral("no"))
                           .arg(panelView->visibleRegion().isEmpty() ? QStringLiteral("empty")
                                                                     : QStringLiteral("not empty"))
                           .arg(top->width())
                           .arg(top->height())
                           .arg(text(place(panel)))
                           .arg(panel->visibleRegion().isEmpty() ? QStringLiteral("empty")
                                                                 : QStringLiteral("not empty"));
      }
      return false;
    }
    // In the panel, or under it where a page lays its buttons out itself
    // (CommandPanel::takeButtons).
    QAbstractButton* ok = nullptr;
    for (QAbstractButton* button : main->findChildren<QAbstractButton*>()) {
      if (button->isVisible() && (button->objectName() == QLatin1String("commandOk") ||
                                  button->objectName() == QLatin1String("commandClose"))) {
        ok = button;
      }
    }
    if (ok == nullptr || !whole(ok) || ok->width() < ok->fontMetrics().horizontalAdvance(ok->text())) {
      m_waitDetail = QStringLiteral("the command panel's OK not shown whole");
      return false;
    }
    int fields = 0;
    for (QWidget* field : panel->findChildren<QWidget*>()) {
      if (!field->isVisible() || (qobject_cast<QLineEdit*>(field) == nullptr &&
                                  qobject_cast<QAbstractSpinBox*>(field) == nullptr &&
                                  qobject_cast<QComboBox*>(field) == nullptr)) {
        continue;
      }
      // A spin box's or a combo box's own line edit counts with its box.
      if (qobject_cast<QAbstractSpinBox*>(field->parentWidget()) != nullptr ||
          qobject_cast<QComboBox*>(field->parentWidget()) != nullptr) {
        continue;
      }
      if (field->height() < field->minimumSizeHint().height()) {
        m_waitDetail = QStringLiteral("command panel field %1 %2 high, its text needs %3")
                           .arg(field->objectName())
                           .arg(field->height())
                           .arg(field->minimumSizeHint().height());
        return false;
      }
      ++fields;
    }
    if (fields == 0) {
      m_waitDetail = QStringLiteral("no field in the command panel");
      return false;
    }
    qInfo().noquote() << QStringLiteral("Interface size layout: %1, device pixel ratio %2, window %3x%4 within the "
                                        "screen; ribbon %5 (%6 captions, %7 buttons); browser %8 (rows %9 high); "
                                        "command panel %10 (%11 fields, OK whole)")
                             .arg(docked ? QStringLiteral("docked") : QStringLiteral("floating"))
                             .arg(top->devicePixelRatioF())
                             .arg(top->width())
                             .arg(top->height())
                             .arg(text(place(holder)))
                             .arg(captions)
                             .arg(buttons)
                             .arg(text(place(browser)))
                             .arg(row.height())
                             .arg(text(place(panelView)))
                             .arg(fields);
    return true;
  }, 10, QStringLiteral("the window, ribbon, Browser or command panel does not fit at the Interface size"));
}

// The command panel's icons (mitcad#7665) at Command panel icon size, else at
// Icon size: counted here, not by panelIconSize.
bool TestDriver::panelIconsFit(int panelPercent, bool required) {
  CommandPanel* panel = nullptr;
  for (auto* candidate : m_main->findChildren<CommandPanel*>()) {
    if (candidate->isVisible()) {
      panel = candidate;
    }
  }
  if (panel == nullptr) {
    m_waitDetail = QStringLiteral("no command panel shown");
    return !required;
  }
  const auto scaled = [panelPercent](int pixels) { return std::max(1, (pixels * panelPercent + 50) / 100); };
  const auto* symbolLabel = panel->findChild<QLabel*>(QStringLiteral("commandSymbol"));
  const int symbol = symbolLabel == nullptr
                         ? 0
                         : static_cast<int>(std::lround(symbolLabel->pixmap().deviceIndependentSize().width()));
  if (symbol != scaled(24)) {
    m_waitDetail = QStringLiteral("the command panel's symbol %1 px, expected %2").arg(symbol).arg(scaled(24));
    return false;
  }
  int choices = 0;
  QList<QPair<QString, QRect>> places;
  for (const QToolButton* button : panel->findChildren<QToolButton*>()) {
    if (!button->isVisible()) {
      continue;
    }
    const QString name = button->objectName();
    const bool tile = button->property("commandChoiceTile").toBool();
    const bool choice = !tile && button->property("choiceLabel").isValid();
    const bool action = name.startsWith(QLatin1String("button_")) && !button->icon().isNull();
    if (!tile && !choice && !action) {
      continue;
    }
    // A tile draws its icon itself, at no icon size of the button's.
    const int side = scaled(tile ? 24 : choice ? 20 : 16);
    if ((!tile && button->iconSize() != QSize(side, side)) || button->width() < side || button->height() < side) {
      m_waitDetail = QStringLiteral("the command panel's button %1 %2x%3 with icons %4, expected icons %5")
                         .arg(name)
                         .arg(button->width())
                         .arg(button->height())
                         .arg(button->iconSize().width())
                         .arg(side);
      return false;
    }
    const QRect place(button->mapTo(panel, QPoint(0, 0)), button->size());
    if (place.left() < 0 || place.right() >= panel->width()) {
      m_waitDetail = QStringLiteral("the command panel's button %1 at %2 to %3 is cut by the panel, %4 wide")
                         .arg(name)
                         .arg(place.left())
                         .arg(place.right())
                         .arg(panel->width());
      return false;
    }
    for (const auto& other : std::as_const(places)) {
      if (other.second.intersects(place)) {
        m_waitDetail = QStringLiteral("the command panel's buttons %1 and %2 overlap").arg(other.first, name);
        return false;
      }
    }
    places.append({name, place});
    if (tile || choice) {
      ++choices;
    }
  }
  for (const QWidget* at = panel->parentWidget(); at != nullptr; at = at->parentWidget()) {
    if (const auto* area = qobject_cast<const QScrollArea*>(at)) {
      if (area->horizontalScrollBar()->maximum() > 0 || panel->width() > area->viewport()->width()) {
        m_waitDetail = QStringLiteral("the command panel, %1 wide, is wider than its view, %2 wide")
                           .arg(panel->width())
                           .arg(area->viewport()->width());
        return false;
      }
      break;
    }
  }
  qInfo().noquote() << QStringLiteral("Command panel icons: %1%, symbol %2, %3 choices, icons %4")
                           .arg(panelPercent)
                           .arg(symbol)
                           .arg(choices)
                           .arg(scaled(20));
  return true;
}

void TestDriver::testTextIconSize(int textPercent, int iconPercent, const QString& family, int panelPercent) {
  whenReady([this, textPercent, iconPercent, family, panelPercent] {
    QWidget* main = m_main.data();
    auto* ribbon = main != nullptr ? main->findChild<Ribbon*>() : nullptr;
    auto* tree = main != nullptr ? main->findChild<QAbstractItemView*>(QStringLiteral("modelBrowserTree")) : nullptr;
    if (main == nullptr || ribbon == nullptr || tree == nullptr) {
      m_waitDetail = QStringLiteral("no design window, ribbon or Browser");
      return false;
    }
    // As the start applied them.
    if (ui_sizes_detail::textPercent != textPercent || ui_sizes_detail::iconPercent != iconPercent) {
      m_waitDetail = QStringLiteral("the run's Text size %1% and Icon size %2%, expected %3% and %4%")
                         .arg(ui_sizes_detail::textPercent)
                         .arg(ui_sizes_detail::iconPercent)
                         .arg(textPercent)
                         .arg(iconPercent);
      return false;
    }
    if (ui_sizes_detail::panelIconPercent != panelPercent) {
      m_waitDetail = QStringLiteral("the run's Command panel icon size %1%, expected %2% (0%: none chosen)")
                         .arg(ui_sizes_detail::panelIconPercent)
                         .arg(panelPercent);
      return false;
    }
    // The application font: its family as drawn, its size the platform's
    // times Text size.
    const QFont font = QApplication::font();
    const QString drawn = QFontInfo(font).family();
    const bool systemFont = family == QLatin1String("system");
    if (systemFont ? ui_sizes_detail::fontChosen
               : (!ui_sizes_detail::fontChosen || drawn.compare(family, Qt::CaseInsensitive) != 0)) {
      m_waitDetail = QStringLiteral("the application font is %1 (%2), expected %3")
                         .arg(drawn, font.family(), family);
      return false;
    }
    const double platform = ui_sizes_detail::platformPointSize;
    if (platform > 0.0 && std::abs(font.pointSizeF() - platform * textPercent / 100.0) > 0.01) {
      m_waitDetail = QStringLiteral("the application font is %1 pt, expected %2% of %3 pt")
                         .arg(font.pointSizeF())
                         .arg(textPercent)
                         .arg(platform);
      return false;
    }
    // The fixed sizes times Icon size, rounded to whole pixels; counted
    // here, not by uiIconSize.
    const auto scaled = [iconPercent](int pixels) { return std::max(1, (pixels * iconPercent + 50) / 100); };
    const QSize browserIcon(scaled(18), scaled(18));
    if (tree->iconSize() != browserIcon) {
      m_waitDetail = QStringLiteral("the Browser's icons %1x%2, expected %3x%4")
                         .arg(tree->iconSize().width())
                         .arg(tree->iconSize().height())
                         .arg(browserIcon.width())
                         .arg(browserIcon.height());
      return false;
    }
    // The toolbar's icons with 3 pixels around them in buttons of the old
    // size (mitcad#2092: 26 and 28 with 5 around): 30 in the toolbar panel
    // (the Mac presentation: the Floating layout, and the Docked one with
    // the top bar of Windows and Linux, mitcad#2082), 32 in the Classic
    // toolbar's.
    // Without labels a toolbar panel's button is the icon's room, a Classic
    // one fits its row.
    const bool floating = ribbon->presentation() == Ribbon::Presentation::Mac;
    const int ribbonSide = scaled(floating ? 30 : 32);
    const QSize ribbonIcon(ribbonSide, ribbonSide);
    const int ribbonRoom = ribbonSide + 2 * 3;
    int buttons = 0;
    int quick = 0;
    for (QToolButton* button : ribbon->findChildren<QToolButton*>()) {
      // The command buttons: shown, with an icon, not a group's caption nor
      // the overflow's arrows, nor a tab bar's own scroll arrows.
      if (!button->isVisible() || button->icon().isNull() || button->toolButtonStyle() == Qt::ToolButtonTextOnly ||
          button->objectName().startsWith(QLatin1String("ribbonMenu_")) ||
          button->objectName().startsWith(QLatin1String("ribbonScroll")) ||
          qobject_cast<const QTabBar*>(button->parentWidget()) != nullptr) {
        continue;
      }
      // The quick-access group's buttons in the tabs' row: 18 pixels times
      // Icon size, smaller (down to 12 times it) where the row is compact,
      // not the 28-pixel command buttons.
      if (button->objectName().startsWith(QLatin1String("quickAccess_"))) {
        const QSize icon = button->iconSize();
        if (icon.width() != icon.height() || icon.width() < scaled(12) || icon.width() > scaled(18) ||
            button->width() < icon.width() || button->height() < icon.height()) {
          m_waitDetail = QStringLiteral("quick-access button %1 %2x%3 with icons %4x%5, expected icons %6 to %7")
                             .arg(button->objectName())
                             .arg(button->width())
                             .arg(button->height())
                             .arg(icon.width())
                             .arg(icon.height())
                             .arg(scaled(12))
                             .arg(scaled(18));
          return false;
        }
        ++quick;
        continue;
      }
      const bool roomWrong = !ribbon->buttonLabels() &&
                             (floating ? button->height() != ribbonRoom : button->height() > ribbonRoom);
      if (roomWrong) {
        m_waitDetail = QStringLiteral("ribbon button %1 %2 high with icons %3, expected %4 (%5 pixels around)")
                           .arg(button->objectName())
                           .arg(button->height())
                           .arg(ribbonSide)
                           .arg(floating ? QStringLiteral("%1").arg(ribbonRoom)
                                         : QStringLiteral("at most %1").arg(ribbonRoom))
                           .arg(3);
        return false;
      }
      if (button->iconSize() != ribbonIcon || button->width() < ribbonSide || button->height() < ribbonSide) {
        m_waitDetail = QStringLiteral("ribbon button %1 %2x%3 with icons %4x%5, expected icons %6x%6")
                           .arg(button->objectName())
                           .arg(button->width())
                           .arg(button->height())
                           .arg(button->iconSize().width())
                           .arg(button->iconSize().height())
                           .arg(ribbonSide);
        return false;
      }
      ++buttons;
    }
    if (buttons == 0) {
      m_waitDetail = QStringLiteral("no ribbon command button shown");
      return false;
    }
    // The timeline's icons at 24 in the 28 cell, 2 pixels around them
    // (mitcad#2092: 22 with 3 around); the strip as high as before at
    // Icon size 100 %, 34 pixels: 5 above the cell, 1 under it.
    const QWidget* strip = main->findChild<QWidget*>(QStringLiteral("timelineStrip"));
    const int timelineIcon = scaled(24);
    const int timelineStrip = 5 + timelineIcon + 4 + 1;
    if (strip == nullptr || strip->property("iconSide").toInt() != timelineIcon || strip->height() != timelineStrip) {
      m_waitDetail = QStringLiteral("the timeline's icons %1 in a strip %2 high, expected %3 in %4")
                         .arg(strip != nullptr ? strip->property("iconSide").toInt() : 0)
                         .arg(strip != nullptr ? strip->height() : 0)
                         .arg(timelineIcon)
                         .arg(timelineStrip);
      return false;
    }
    // The icons Qt's style sizes (mitcad#1561): the application's style
    // inside Icon size's proxy (at every Icon size since mitcad#2084); a
    // ribbon group's menu (else a menu made here) and a combo box without
    // an icon size of its own at the style's small icon size times Icon
    // size, the style made afresh from its key giving the size at 100 %.
    const QString styleName = applicationStyleKey();
    if (!applicationStyleWrapped()) {
      m_waitDetail = QStringLiteral("the style %1 is not inside Icon size's proxy at Icon size %2%")
                         .arg(styleName)
                         .arg(iconPercent);
      return false;
    }
    const std::unique_ptr<QStyle> unscaled(QStyleFactory::create(styleName));
    if (unscaled == nullptr) {
      m_waitDetail = QStringLiteral("no style of the key '%1'").arg(styleName);
      return false;
    }
    QMenu* menu = nullptr;
    for (QToolButton* button : ribbon->findChildren<QToolButton*>()) {
      if (button->objectName().startsWith(QLatin1String("ribbonMenu_")) && button->menu() != nullptr) {
        menu = button->menu();
        break;
      }
    }
    std::unique_ptr<QMenu> madeMenu;
    if (menu == nullptr) {
      madeMenu = std::make_unique<QMenu>(ribbon);
      menu = madeMenu.get();
    }
    const int menuBase = unscaled->pixelMetric(QStyle::PM_SmallIconSize, nullptr, menu);
    const int menuIcon = menu->style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, menu);
    if (menuIcon != scaled(menuBase)) {
      m_waitDetail = QStringLiteral("menu %1's icons %2 px, expected %3 (the style's %4 times Icon size)")
                         .arg(menu->objectName())
                         .arg(menuIcon)
                         .arg(scaled(menuBase))
                         .arg(menuBase);
      return false;
    }
    // Not shown: a child of the ribbon, so that it takes the style the
    // window's widgets take.
    QComboBox combo(ribbon);
    combo.setObjectName(QStringLiteral("textIconSizeProbe"));
    const int comboBase = unscaled->pixelMetric(QStyle::PM_SmallIconSize, nullptr, &combo);
    const QSize comboIcon = combo.iconSize();
    if (comboIcon != QSize(scaled(comboBase), scaled(comboBase))) {
      m_waitDetail = QStringLiteral("a combo box's icons %1x%2, expected %3x%3 (the style's %4 times Icon size)")
                         .arg(comboIcon.width())
                         .arg(comboIcon.height())
                         .arg(scaled(comboBase))
                         .arg(comboBase);
      return false;
    }
    if (!panelIconsFit(panelPercent != 0 ? panelPercent : iconPercent, panelPercent != 0)) {
      return false;
    }
    const QString styleIcons = QStringLiteral("style %1, menu icons %2x%2 (the style's %3 px), combo box icons %4x%5 "
                                              "(the style's %6 px)")
                                   .arg(styleName)
                                   .arg(menuIcon)
                                   .arg(menuBase)
                                   .arg(comboIcon.width())
                                   .arg(comboIcon.height())
                                   .arg(comboBase);
    qInfo().noquote() << QStringLiteral("Text and icon size layout: font %1, %2 pt; browser icons %3x%4; ribbon %5 "
                                        "buttons, icons %6x%6; timeline icons %7 in a strip %8 high; quick access %9 buttons; %10")
                             .arg(drawn)
                             .arg(font.pointSizeF())
                             .arg(browserIcon.width())
                             .arg(browserIcon.height())
                             .arg(buttons)
                             .arg(ribbonSide)
                             .arg(timelineIcon)
                             .arg(timelineStrip)
                             .arg(quick)
                             .arg(styleIcons);
    return true;
  }, 10, QStringLiteral("the application font, the Browser's, the ribbon's or the style's icons are not at Text and "
                        "Icon size"));
}

void TestDriver::testSketchFinishLayout() {
  whenReady([this] {
    QWidget* window = m_main.data();
    if (window == nullptr || window->findChild<QWidget*>(QStringLiteral("titleFinishSketch")) != nullptr) {
      return false;
    }
    auto* action = window->findChild<QAction*>(QStringLiteral("command_sketch.finish"));
    auto* ribbon = window->findChild<Ribbon*>();
    auto* palette = window->findChild<QToolButton*>(QStringLiteral("paletteFinish"));
    auto* group = ribbon ? ribbon->findChild<QToolButton*>(QStringLiteral("ribbonMenu_SKETCH/FINISH SKETCH")) : nullptr;
    if (action == nullptr || !action->isEnabled() || ribbon == nullptr || group == nullptr ||
        !group->isVisible() || group->menu() == nullptr || !group->menu()->actions().contains(action) ||
        palette == nullptr || !palette->isVisible() || !palette->isEnabled() || palette->defaultAction() != action) {
      return false;
    }
    if (!ribbon->rect().contains(QRect(group->mapTo(ribbon, QPoint()), group->size()))) {
      return false;
    }
    auto* title = window->findChild<TitleBar*>();
    if (chromeStyle() == ChromeStyle::Floating && title == nullptr) {
      return false;
    }
    if (title != nullptr) {
      for (QToolButton* button : title->findChildren<QToolButton*>()) {
        if (button->defaultAction() == action) return false;
      }
      // The row's last control: the search field, in the Floating row of
      // Windows and Linux the version (mitcad#1990: the search field is the
      // toolbar panel's there).
      QWidget* search = title->findChild<QWidget*>(title->isFloatingRow() ? QStringLiteral("titleVersion")
                                                                          : QStringLiteral("titleSearch"));
      QLayout* row = title->layout();
      // It is the final layout item and reaches its normal right margin:
      // removing Finish Sketch must release its whole slot and spacing.
      if (search == nullptr || row == nullptr || row->indexOf(search) != row->count() - 1 ||
          title->width() - search->geometry().right() - 1 != row->contentsMargins().right()) {
        return false;
      }
      if (title->isFloatingRow()) {
        for (const auto& part : title->rowParts()) {
          if (part.first == QLatin1String("titleFinishSketch")) return false;
        }
        // The flat top bar takes the mouse across its whole width
        // (mitcad#1990). No stale control-only mouse mask may survive.
        if (!title->mask().isEmpty()) return false;
      }
    }
    qInfo() << "Sketch finish layout: title none, ribbon and palette enabled, no reserved title slot";
    return true;
  }, 6, QStringLiteral("duplicate title Finish Sketch, stale title slot/mask, or missing ribbon/palette action"));
}

// This file's steps (mitcad#2173): their specs and their chain.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"expect-sketch-finish-layout", 0, 0, TestDriver::kIdle},
    {"expect-ribbon-labels", 1, -1, TestDriver::kIdle},
    {"expect-ribbon-scroll", 1, 1, TestDriver::kIdle},
    // The design in front shows its ribbon, Browser and navigation bar, the
    // Docked view below the ribbon (mitcad#1451).
    {"expect-design-chrome", 0, 0, TestDriver::kIdle},
    // The window, the ribbon, the Browser and a command panel at the
    // Interface size's device pixel ratio (mitcad#1495).
    {"expect-interface-size", 1, 1, TestDriver::kIdle},
    // Preferences' Text size, Icon size and Font as the run applied them
    // (mitcad#1556).
    {"expect-text-icon-size", 3, 4, TestDriver::kIdle},
    // The window's accessibility tree walked as a client reads it, its
    // nodes per subtree and the walk's time in the log; over the limits
    // fails (mitcad#2227). A third number also lists the subtrees of that
    // many nodes, the hidden ones' too.
    {"accessible-tree", 0, 3, TestDriver::kIdle},
    // Windows: a UI Automation client (mitcad-uia-walk) reads the whole
    // window in one bulk read within the time (mitcad#2227).
    {"uia-walk", 1, 2, TestDriver::kIdle},
    // The accessible name of a shown control in the window the steps go to
    // (mitcad#6998); `labelled`: the label beside it says so too, by which a
    // drop-down is named on Linux (mitcad#7922).
    {"expect-accessible-name", 2, 3, TestDriver::kIdle},
    // A tab of the shown workspace, in sight or folded (mitcad#6074).
    {"ribbon-tab", 1, 1, TestDriver::kInputOfMain},
    // macOS: the windows read through their native accessibility elements,
    // in this process (mitcad#7362).
    {"native-accessibility", 0, 0, TestDriver::kIdle},
    // macOS: an accessibility client (mitcad-ax-walk) started, which reads
    // the windows over and over until ax-client-end.
    {"ax-client", 1, 1, TestDriver::kIdle},
    {"ax-client-end", 0, 0, TestDriver::kIdle},
    // A real click on a command's row of the open menu (mitcad#7828).
    {"row-click", 1, 3, TestDriver::kInputOfTarget},
};

} // namespace

const TestDriver::StepArea TestDriver::kChromeSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runChromeStep};

void TestDriver::runChromeStep(const QString& name, const QStringList& a, int line) {
  if (name == QLatin1String("expect-sketch-finish-layout")) {
    testSketchFinishLayout();
  } else if (name == QLatin1String("expect-ribbon-labels")) {
    testRibbonLabels(a);
  } else if (name == QLatin1String("expect-ribbon-scroll")) {
    if (a.at(0) != QLatin1String("none") && a.at(0) != QLatin1String("start") &&
        a.at(0) != QLatin1String("scrolled")) {
      fail(line, QStringLiteral("expect-ribbon-scroll none|start|scrolled"));
      return;
    }
    testRibbonScroll(a.at(0));
  } else if (name == QLatin1String("expect-design-chrome")) {
    testDesignChrome();
  } else if (name == QLatin1String("expect-interface-size")) {
    // `any`: the layout at whatever ratio the screen gives (0).
    bool ok = a.at(0) == QLatin1String("any");
    const double ratio = ok ? 0.0 : a.at(0).toDouble(&ok);
    if (!ok || ratio < 0.0 || (ratio == 0.0 && a.at(0) != QLatin1String("any"))) {
      fail(line, QStringLiteral("expect-interface-size <device pixel ratio|any>")); return;
    }
    testInterfaceSize(ratio);
  } else if (name == QLatin1String("expect-text-icon-size")) {
    bool textOk = false;
    bool iconOk = false;
    const int textPercent = a.at(0).toInt(&textOk);
    const int iconPercent = a.at(1).toInt(&iconOk);
    bool panelOk = true;
    const int panelPercent = a.size() > 3 ? a.at(3).toInt(&panelOk) : 0;
    if (!textOk || !iconOk || !panelOk) {
      fail(line, QStringLiteral("expect-text-icon-size <text%> <icon%> <family|system> [<panel%>]")); return;
    }
    testTextIconSize(textPercent, iconPercent, a.at(2), panelPercent);
  } else if (name == QLatin1String("accessible-tree")) {
    bool nodesOk = true;
    bool msOk = true;
    const int maxNodes = a.size() > 0 ? a.at(0).toInt(&nodesOk) : 0;
    const int maxMs = a.size() > 1 ? a.at(1).toInt(&msOk) : 0;
    bool detailOk = true;
    const int detail = a.size() > 2 ? a.at(2).toInt(&detailOk) : 0;
    if (!nodesOk || !msOk || !detailOk || maxNodes < 0 || maxMs < 0 || detail < 0) {
      fail(line, QStringLiteral("accessible-tree [<max nodes> [<max ms> [<detail nodes>]]]"));
      return;
    }
    testAccessibleTree(line, maxNodes, maxMs, detail);
  } else if (name == QLatin1String("uia-walk")) {
    bool msOk = true;
    const int maxMs = a.size() > 1 ? a.at(1).toInt(&msOk) : 0;
    if (!msOk || maxMs < 0) {
      fail(line, QStringLiteral("uia-walk <client> [<max ms>]"));
      return;
    }
    testUiaWalk(line, a.at(0), maxMs);
  } else if (name == QLatin1String("expect-accessible-name")) {
    const QRegularExpression pattern(a.at(1));
    const bool labelled = a.size() > 2;
    if (!pattern.isValid() || (labelled && a.at(2) != QLatin1String("labelled"))) {
      fail(line, QStringLiteral("expect-accessible-name <objectName> <regex> [labelled]"));
      return;
    }
    QWidget* control = testdriver::namedWidget(targetWindow(), a.at(0));
    if (control == nullptr || !control->isVisible()) {
      fail(line, QStringLiteral("expect-accessible-name: no shown control '%1'").arg(a.at(0)));
      return;
    }
    if (!pattern.match(control->accessibleName()).hasMatch()) {
      fail(line, QStringLiteral("expect-accessible-name: '%1' is named '%2'").arg(a.at(0), control->accessibleName()));
      return;
    }
    if (labelled) {
      QAccessibleInterface* accessible = QAccessible::queryAccessibleInterface(control);
      const auto labels = accessible != nullptr ? accessible->relations(QAccessible::Label)
                                                : QList<std::pair<QAccessibleInterface*, QAccessible::Relation>>();
      const bool said = std::any_of(labels.cbegin(), labels.cend(), [&pattern](const auto& label) {
        return label.first != nullptr && pattern.match(label.first->text(QAccessible::Name)).hasMatch();
      });
      if (!said) {
        fail(line, QStringLiteral("expect-accessible-name: no such label belongs to '%1'").arg(a.at(0)));
        return;
      }
    }
    qInfo().noquote() << QStringLiteral("Accessible name of %1: %2").arg(a.at(0), control->accessibleName());
  } else if (name == QLatin1String("ribbon-tab")) {
    // Clicked at its place; a tab folded into the » of a row too narrow for
    // every tab shown as its entry there shows it. The » itself is clicked
    // by the UI test simulate-bar.
    const auto* window = m_main.data();
    auto* ribbon = window != nullptr ? window->findChild<Ribbon*>() : nullptr;
    if (ribbon == nullptr) {
      fail(line, QStringLiteral("ribbon-tab: no toolbar"));
      return;
    }
    if (ribbon->isTabFolded(a.at(0))) {
      qDebug().noquote() << QStringLiteral("TestDriver: ribbon-tab %1: from the » of the folded tabs").arg(a.at(0));
      ribbon->showTab(a.at(0));
      return;
    }
    Step click;
    click.line = line;
    click.name = QStringLiteral("click-logged");
    click.args = QStringList{QStringLiteral("^Ribbon tab %1 at ").arg(QRegularExpression::escape(a.at(0)))};
    run(click);
  } else if (name == QLatin1String("row-click")) {
    // The pointer's own events at the row, where `popup` only chooses it: a
    // click with a modifier (mitcad#7828).
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    QString error;
    if (!testdriver::parseMouseOptions(a, 1, button, modifiers, error)) {
      fail(line, error);
      return;
    }
    const auto row = [command = QStringLiteral("command_") + a.at(0)](const QMenu* menu) -> QAction* {
      if (menu == nullptr || !menu->isVisible()) return nullptr;
      const QList<QAction*> actions = menu->actions();
      const auto found = std::find_if(actions.cbegin(), actions.cend(), [&command](const QAction* action) {
        return action->objectName() == command && action->isVisible();
      });
      return found != actions.cend() ? *found : nullptr;
    };
    const auto open = std::make_shared<QPointer<QMenu>>();
    whenReady(
        [row, open] {
          *open = qobject_cast<QMenu*>(QApplication::activePopupWidget());
          return row(open->data()) != nullptr;
        },
        6, QStringLiteral("no row of %1 in an open menu").arg(a.at(0)), [this, row, open, button, modifiers] {
          const auto send = [row, open, modifiers](QEvent::Type kind, Qt::MouseButton pressed, Qt::MouseButtons held) {
            QMenu* menu = open->data();
            QAction* action = row(menu);
            if (action == nullptr) return;
            const QPointF at = menu->actionGeometry(action).center();
            QMouseEvent event(kind, at, menu->mapToGlobal(at), pressed, held, modifiers);
            QCoreApplication::sendEvent(menu, &event);
          };
          queue([send] { send(QEvent::MouseMove, Qt::NoButton, Qt::NoButton); });
          queue([send, button] { send(QEvent::MouseButtonPress, button, button); });
          queue([send, button] { send(QEvent::MouseButtonRelease, button, Qt::NoButton); });
        });
  } else if (name == QLatin1String("native-accessibility")) {
    testNativeAccessibility(line);
  } else if (name == QLatin1String("ax-client")) {
    testAxClient(line, a.at(0));
  } else if (name == QLatin1String("ax-client-end")) {
    testAxClientEnd(line);
  }
}

void TestDriver::testAccessibleTree(int line, int maxNodes, int maxMs, int detail) {
  QWidget* window = topWindow();
  if (window == nullptr) {
    fail(line, QStringLiteral("accessible-tree: no window"));
    return;
  }
  const AccessibleTreeStats stats = walkAccessibleTree(window);
  qInfo().noquote() << QStringLiteral("Accessible tree: %1 nodes (%2 invisible children skipped), depth %3, "
                                      "widest %4 children (%5), walk %6 ms%7")
                           .arg(stats.nodes)
                           .arg(stats.invisible)
                           .arg(stats.maxDepth)
                           .arg(stats.widest)
                           .arg(stats.widestNode)
                           .arg(stats.ms)
                           .arg(stats.truncated ? QStringLiteral(", stopped at the limit") : QString());
  const AccessibleTreeStats listed = detail > 0 ? walkAccessibleTree(window, true, 0.0, detail) : stats;
  if (detail > 0) {
    qInfo().noquote()
        << QStringLiteral("Accessible hidden: %1 nodes below the invisible children").arg(listed.hiddenNodes);
  }
  for (const QString& subtree : listed.subtrees) {
    qInfo().noquote() << QStringLiteral("Accessible subtree: %1").arg(subtree);
  }
  if ((maxNodes > 0 && stats.nodes > maxNodes) || (maxMs > 0 && stats.ms > maxMs)) {
    fail(line, QStringLiteral("accessible-tree: %1 nodes in %2 ms, more than %3 nodes or %4 ms")
                   .arg(stats.nodes)
                   .arg(stats.ms)
                   .arg(maxNodes)
                   .arg(maxMs));
  }
}

void TestDriver::testUiaWalk(int line, const QString& client, int maxMs) {
#ifdef Q_OS_WIN
  // The client reads the window from its own process while this one's
  // event loop serves the read.
  auto* process = new QProcess(this);
  process->setProcessChannelMode(QProcess::MergedChannels);
  QWidget* window = topWindow();
  if (window == nullptr) {
    process->deleteLater();
    fail(line, QStringLiteral("uia-walk: no window"));
    return;
  }
  // It stays a moment after the read, as a reading program lives on.
  QStringList arguments{QString::number(QCoreApplication::applicationPid()),
                        QString::number(static_cast<quint64>(window->winId())), QStringLiteral("--hold"),
                        QStringLiteral("3000")};
  process->start(client, arguments);
  whenReady([process] { return process->state() == QProcess::NotRunning; }, 120,
            QStringLiteral("uia-walk: the UI Automation client did not end"), [this, process, line, maxMs] {
              const QString output = QString::fromLocal8Bit(process->readAll()).trimmed();
              const bool ran = process->exitStatus() == QProcess::NormalExit && process->exitCode() == 0;
              process->deleteLater();
              qInfo().noquote() << QStringLiteral("UIA client: %1").arg(output);
              static const QRegularExpression timed(QStringLiteral(R"(in (\d+) ms)"));
              const QRegularExpressionMatch match = timed.match(output);
              const int ms = match.hasMatch() ? match.captured(1).toInt() : -1;
              if (!ran || ms < 0) {
                fail(line, QStringLiteral("uia-walk: the client's read failed: %1").arg(output));
              } else if (maxMs > 0 && ms > maxMs) {
                fail(line, QStringLiteral("uia-walk: the read took %1 ms, more than %2 ms").arg(ms).arg(maxMs));
              }
            });
#else
  Q_UNUSED(client);
  Q_UNUSED(maxMs);
  fail(line, QStringLiteral("uia-walk: UI Automation is Windows only"));
#endif
}

void TestDriver::testNativeAccessibility(int line) {
#ifdef Q_OS_MACOS
  const mac::NativeAccessibilityRead read = mac::readNativeAccessibility();
  if (!read.fault.isEmpty()) {
    fail(line, QStringLiteral("native-accessibility: %1").arg(read.fault));
    return;
  }
  qInfo().noquote() << QStringLiteral("Native accessibility: %1 elements, %2 lists, %3 selected items; "
                                      "%4 elements read before, %5 of them gone")
                           .arg(read.elements)
                           .arg(read.views)
                           .arg(read.selected)
                           .arg(read.earlier)
                           .arg(read.obsolete);
#else
  fail(line, QStringLiteral("native-accessibility: macOS only"));
#endif
}

void TestDriver::testAxClient(int line, const QString& client) {
#ifdef Q_OS_MACOS
  auto* process = new QProcess(this);
  process->setObjectName(QStringLiteral("axClient"));
  process->setProcessChannelMode(QProcess::MergedChannels);
  process->start(client, {QString::number(QCoreApplication::applicationPid())});
  if (!process->waitForStarted()) {
    fail(line, QStringLiteral("ax-client: %1 did not start").arg(client));
    process->deleteLater();
  }
#else
  Q_UNUSED(client);
  fail(line, QStringLiteral("ax-client: macOS only"));
#endif
}

void TestDriver::testAxClientEnd(int line) {
  auto* process = findChild<QProcess*>(QStringLiteral("axClient"));
  if (process == nullptr) {
    fail(line, QStringLiteral("ax-client-end: no client was started"));
    return;
  }
  process->terminate();
  // The request under way is still answered by this event loop.
  whenReady([process] { return process->state() == QProcess::NotRunning; }, 30,
            QStringLiteral("ax-client-end: the client did not end"), [this, process, line] {
              // 77: the system lets the client read no other application.
              constexpr int kNotPermitted = 77;
              const QString output = QString::fromLocal8Bit(process->readAll()).trimmed();
              const int code = process->exitStatus() == QProcess::NormalExit ? process->exitCode() : -1;
              process->setObjectName(QString());
              process->deleteLater();
              qInfo().noquote() << output;
              if (code != 0 && code != kNotPermitted) {
                fail(line, QStringLiteral("ax-client-end: the client's reads failed: %1").arg(output));
              }
            });
}

} // namespace mitcad
