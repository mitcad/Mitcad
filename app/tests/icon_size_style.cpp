// SPDX-License-Identifier: MIT
// Icon size for the icons Qt's style sizes (mitcad#1561,
// framework/IconSizeStyle.hpp): IconSizeStyle multiplies the style's icon
// pixel metrics by Icon size, once (a metric the base style computes from
// another through its proxy is not multiplied twice), and leaves the other
// metrics alone; a combo box and a menu in it take their icons at that
// size; the style keys are found through the proxy; the application's
// style is wrapped at every Icon size (since mitcad#2084, which draws the
// pop-up lists' rows in it, tests/popup_list_rows.cpp; it also draws the
// popups' border over the portable style, mitcad#2081,
// tests/popup_border.cpp); a dialog's standard buttons and a message box's
// get no icon from it, also over a style that would give them the GTK
// platform theme's (mitcad#5569). The run's Icon size and the
// application's style are put back afterwards.
#include "UnitTests.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/PanelIcons.hpp"

#include <algorithm>
#include <cstdio>
#include <memory>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QApplication>
#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QMenu>
#include <QMessageBox>
#include <QProxyStyle>
#include <QPushButton>
#include <QStyle>
#include <QStyleFactory>
#include <QStringList>

#include "framework/UiSizes.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "icon_size_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// `pixels` times `percent`, rounded to whole pixels: counted here, not by
// uiIconSize.
int times(int pixels, int percent) { return std::max(1, (pixels * percent + 50) / 100); }

// The key of Qt's own portable style, found by its class (as
// WindowsTheme.cpp does), else the first style Qt offers.
QString portableStyleKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return keys.isEmpty() ? QString() : keys.constFirst();
}

void metricTests() {
  CHECK(mitcad::iconSizeMetric(QStyle::PM_SmallIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_ToolBarIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_ButtonIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_ListViewIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_TabBarIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_MessageBoxIconSize));
  CHECK(mitcad::iconSizeMetric(QStyle::PM_LineEditIconSize));
  CHECK(!mitcad::iconSizeMetric(QStyle::PM_DefaultFrameWidth));
  CHECK(!mitcad::iconSizeMetric(QStyle::PM_ScrollBarExtent));
  CHECK(!mitcad::iconSizeMetric(QStyle::PM_DockWidgetSeparatorExtent));
}

void styleTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const int icon = detail::iconPercent;
  const QString key = portableStyleKey();
  const std::unique_ptr<QStyle> plain(QStyleFactory::create(key));
  CHECK(plain != nullptr);
  if (plain == nullptr) {
    return;
  }
  const int small = plain->pixelMetric(QStyle::PM_SmallIconSize);
  const int tabBar = plain->pixelMetric(QStyle::PM_TabBarIconSize);
  const int listView = plain->pixelMetric(QStyle::PM_ListViewIconSize);
  const int toolBar = plain->pixelMetric(QStyle::PM_ToolBarIconSize);
  const int frame = plain->pixelMetric(QStyle::PM_DefaultFrameWidth);
  CHECK(small > 0);

  const std::unique_ptr<mitcad::IconSizeStyle> scaling(
      new mitcad::IconSizeStyle(QStyleFactory::create(key)));
  // Its key is the style's inside it.
  CHECK(mitcad::styleKey(scaling.get()).compare(plain->name(), Qt::CaseInsensitive) == 0);
  CHECK(mitcad::styleKey(plain.get()) == plain->name());
  CHECK(mitcad::styleKey(nullptr).isEmpty());

  // 100 %: the style's own sizes.
  detail::iconPercent = 100;
  CHECK(scaling->pixelMetric(QStyle::PM_SmallIconSize) == small);
  CHECK(scaling->pixelMetric(QStyle::PM_TabBarIconSize) == tabBar);

  for (const int percent : {150, 80, 200}) {
    detail::iconPercent = percent;
    CHECK(scaling->pixelMetric(QStyle::PM_SmallIconSize) == times(small, percent));
    CHECK(scaling->pixelMetric(QStyle::PM_ToolBarIconSize) == times(toolBar, percent));
    // Computed by the style from the small icon size through its proxy:
    // multiplied once.
    CHECK(scaling->pixelMetric(QStyle::PM_TabBarIconSize) == times(tabBar, percent));
    CHECK(scaling->pixelMetric(QStyle::PM_ListViewIconSize) == times(listView, percent));
    // Not an icon's size.
    CHECK(scaling->pixelMetric(QStyle::PM_DefaultFrameWidth) == frame);
    // A combo box and a menu without a size of their own.
    QComboBox combo;
    combo.setStyle(scaling.get());
    CHECK(combo.iconSize() == QSize(times(small, percent), times(small, percent)));
    QMenu menu;
    menu.setStyle(scaling.get());
    CHECK(menu.style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, &menu) == times(small, percent));
    // A size the code set stays as it is (uiIconSize already has Icon size).
    combo.setIconSize(QSize(20, 20));
    CHECK(combo.iconSize() == QSize(20, 20));
  }

  // In a command's panel at Command panel icon size (mitcad#7665), once one
  // is chosen; a color swatch's button there and everything else stay at Icon
  // size. The panel's drop-down goes with it, its menu does not.
  const int panelIcons = detail::panelIconPercent;
  detail::iconPercent = 80;
  {
    QWidget panel;
    mitcad::markPanelIcons(&panel);
    QComboBox inPanel(&panel);
    QPushButton swatch(&panel);
    mitcad::markPanelIcons(&swatch, false);
    QMenu menu(&panel);
    QComboBox outside;
    for (QWidget* widget : {static_cast<QWidget*>(&inPanel), static_cast<QWidget*>(&swatch),
                            static_cast<QWidget*>(&menu), static_cast<QWidget*>(&outside)}) {
      widget->setStyle(scaling.get());
    }
    const auto side = [&scaling](const QWidget* widget) {
      return scaling->pixelMetric(QStyle::PM_SmallIconSize, nullptr, widget);
    };
    detail::panelIconPercent = mitcad::kPanelIconSizeUnset;
    CHECK(side(&inPanel) == times(small, 80));
    detail::panelIconPercent = 150;
    CHECK(inPanel.iconSize() == QSize(times(small, 150), times(small, 150)));
    CHECK(side(inPanel.view()) == times(small, 150));
    CHECK(side(&swatch) == times(small, 80));
    CHECK(side(&menu) == times(small, 80));
    CHECK(side(&outside) == times(small, 80));
    CHECK(mitcad::iconSizeIn(&inPanel, 16) == 24);
    CHECK(mitcad::iconSizeIn(&outside, 16) == 13);
  }
  detail::panelIconPercent = panelIcons;
  detail::iconPercent = icon;
}

void applicationTests() {
  namespace detail = mitcad::ui_sizes_detail;
  const int icon = detail::iconPercent;
  const QString kept = mitcad::applicationStyleKey();
  const QString key = portableStyleKey();
  CHECK(!kept.isEmpty());

  // 100 %: wrapped too, with the style's own icon sizes.
  detail::iconPercent = 100;
  QApplication::setStyle(key);
  CHECK(!mitcad::applicationStyleWrapped());
  CHECK(mitcad::applyIconSizeToApplicationStyle().endsWith(QStringLiteral(" with the style's icons at 100%")));
  CHECK(mitcad::applicationStyleWrapped());
  CHECK(mitcad::applicationStyleKey().compare(key, Qt::CaseInsensitive) == 0);
  const int small = QApplication::style()->pixelMetric(QStyle::PM_SmallIconSize);
  {
    const std::unique_ptr<QStyle> plain(QStyleFactory::create(key));
    CHECK(plain != nullptr && small == plain->pixelMetric(QStyle::PM_SmallIconSize));
  }
  CHECK(mitcad::setApplicationStyle(key));
  CHECK(mitcad::applicationStyleWrapped());

  // 150 % from Qt's own style: wrapped once, the key still the style's,
  // its icons larger.
  detail::iconPercent = 150;
  QApplication::setStyle(key);
  const QString applied = mitcad::applyIconSizeToApplicationStyle();
  CHECK(applied.endsWith(QStringLiteral(" with the style's icons at 150%")));
  CHECK(mitcad::applicationStyleWrapped());
  CHECK(mitcad::applicationStyleKey().compare(key, Qt::CaseInsensitive) == 0);
  CHECK(QApplication::style()->pixelMetric(QStyle::PM_SmallIconSize) == times(small, 150));
  const QStyle* wrapped = QApplication::style();
  CHECK(mitcad::applyIconSizeToApplicationStyle() == applied);
  CHECK(QApplication::style() == wrapped);
  QComboBox combo;
  CHECK(combo.iconSize() == QSize(times(small, 150), times(small, 150)));

  // Another style by its key (as Windows 10's app mode swaps them): wrapped
  // too.
  CHECK(mitcad::setApplicationStyle(key));
  CHECK(mitcad::applicationStyleWrapped());
  CHECK(QApplication::style() != wrapped);
  CHECK(!mitcad::setApplicationStyle(QStringLiteral("No Such Style 1561")));
  CHECK(mitcad::applicationStyleWrapped());

  // Back as it was.
  detail::iconPercent = 100;
  QApplication::setStyle(kept);
  CHECK(!mitcad::applicationStyleWrapped());
  detail::iconPercent = icon;
}

// A style that gives a dialog's standard buttons icons, as Qt's GTK
// platform theme makes the portable style do (QCommonStyle reads the
// theme's DialogButtonBoxButtonsHaveIcons): the offscreen platform's theme
// does not, so the test asks for them itself.
class ButtonIconsStyle final : public QProxyStyle {
public:
  explicit ButtonIconsStyle(QStyle* base) : QProxyStyle(base) {}
  int styleHint(StyleHint hint, const QStyleOption* option = nullptr, const QWidget* widget = nullptr,
                QStyleHintReturn* returnData = nullptr) const override {
    if (hint == SH_DialogButtonBox_ButtonsHaveIcons) {
      return 1;
    }
    return QProxyStyle::styleHint(hint, option, widget, returnData);
  }
};

// Dialog buttons text only (mitcad#5569): over a style that would give
// them the platform's icons, the hint is 0, and a button box's and a
// message box's OK, Cancel, Apply and Close have no icon.
void dialogButtonTests() {
  const QString key = portableStyleKey();
  const QString kept = mitcad::applicationStyleKey();
  const QDialogButtonBox::StandardButtons standard =
      QDialogButtonBox::Ok | QDialogButtonBox::Cancel | QDialogButtonBox::Apply | QDialogButtonBox::Close;
  {
    const std::unique_ptr<QStyle> icons(new ButtonIconsStyle(QStyleFactory::create(key)));
    CHECK(icons->styleHint(QStyle::SH_DialogButtonBox_ButtonsHaveIcons) == 1);
    const std::unique_ptr<mitcad::IconSizeStyle> wrapped(
        new mitcad::IconSizeStyle(new ButtonIconsStyle(QStyleFactory::create(key))));
    CHECK(wrapped->styleHint(QStyle::SH_DialogButtonBox_ButtonsHaveIcons) == 0);
    // A box reads the hint from its own style as it makes its buttons.
    QDialogButtonBox box;
    box.setStyle(wrapped.get());
    box.setStandardButtons(standard);
    CHECK(box.buttons().size() == 4);
    for (QAbstractButton* button : box.buttons()) {
      CHECK(button->icon().isNull());
    }
  }
  // The application's style as main.cpp wraps it: a dialog's button box and
  // a message box made under it.
  QApplication::setStyle(new mitcad::IconSizeStyle(new ButtonIconsStyle(QStyleFactory::create(key))));
  {
    QDialog dialog;
    auto* box = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
    CHECK(box->button(QDialogButtonBox::Ok) != nullptr && box->button(QDialogButtonBox::Ok)->icon().isNull());
    CHECK(box->button(QDialogButtonBox::Cancel) != nullptr &&
          box->button(QDialogButtonBox::Cancel)->icon().isNull());
    QMessageBox message(QMessageBox::Question, QStringLiteral("Question"), QStringLiteral("Go on?"),
                        QMessageBox::Ok | QMessageBox::Cancel);
    CHECK(message.button(QMessageBox::Ok) != nullptr && message.button(QMessageBox::Ok)->icon().isNull());
    CHECK(message.button(QMessageBox::Cancel) != nullptr && message.button(QMessageBox::Cancel)->icon().isNull());
  }
  QApplication::setStyle(kept);
}

} // namespace

int iconSizeStyleTests() {
  metricTests();
  styleTests();
  applicationTests();
  dialogButtonTests();
  return failures;
}
MITCAD_UNIT_TEST(iconSizeStyleTests);
