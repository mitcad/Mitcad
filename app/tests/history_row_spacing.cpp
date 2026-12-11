// SPDX-License-Identifier: MIT
// The History list rows' spacing (mitcad#4121, GitHub mitcad/Mitcad#1384):
// the preference (Standard without a saved choice, Compact and Comfortable
// saved and read back as the next start reads them, Restore Defaults saving
// Standard, an unknown value read as Standard, carried by settings export and
// import, independent of the Browser's row spacing), and the rows of a tree
// with the Browser's row painting (browserRows::installDelegate, as the
// History list has it) in the Floating and the Docked layout: Compact lower
// than Standard but never below the icon and the name, Comfortable higher,
// another tree's rows (the Browser's) at their own spacing.
#include "UnitTests.hpp"
#include "browser/BrowserPreferences.hpp"
#include "browser/BrowserRows.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/SettingsTransfer.hpp"
#include "framework/UiSizes.hpp"

#include <algorithm>
#include <cstdio>

#include <QApplication>
#include <QCoreApplication>
#include <QFontMetrics>
#include <QIcon>
#include <QObject>
#include <QPixmap>
#include <QSettings>
#include <QString>
#include <QStyledItemDelegate>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QTreeWidgetItem>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "history_row_spacing.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kSpacingKey = QStringLiteral("timeline/historyRowSpacing");
const QString kBrowserKey = QStringLiteral("browser/rowSpacing");

// What the settings file holds now, as the next start reads it.
QString savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key).toString();
}

void preferenceTests() {
  int told = 0;
  int browserTold = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::historyRowSpacingChanged,
                       [&told] { ++told; });
  const QMetaObject::Connection browserCounting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::rowSpacingChanged,
                       [&browserTold] { ++browserTold; });

  // The default: Standard, nothing saved.
  CHECK(!QSettings().contains(kSpacingKey));
  CHECK(historyRowSpacing() == BrowserRowSpacing::Standard);

  // Compact saved (the next start reads it) and read back; the windows told
  // once per change; the Browser's spacing neither changed nor told.
  setHistoryRowSpacing(BrowserRowSpacing::Compact);
  CHECK(savedValue(kSpacingKey) == QStringLiteral("compact"));
  CHECK(historyRowSpacing() == BrowserRowSpacing::Compact);
  CHECK(told == 1);
  CHECK(browserRowSpacing() == BrowserRowSpacing::Standard);
  CHECK(!QSettings().contains(kBrowserKey));
  CHECK(browserTold == 0);
  setHistoryRowSpacing(BrowserRowSpacing::Compact); // no change
  CHECK(told == 1);
  setHistoryRowSpacing(BrowserRowSpacing::Comfortable);
  CHECK(savedValue(kSpacingKey) == QStringLiteral("comfortable"));
  CHECK(historyRowSpacing() == BrowserRowSpacing::Comfortable);
  CHECK(told == 2);

  // The Browser's spacing leaves the History list's as it is.
  setBrowserRowSpacing(BrowserRowSpacing::Compact);
  CHECK(historyRowSpacing() == BrowserRowSpacing::Comfortable);
  CHECK(told == 2);
  CHECK(browserTold == 1);
  setBrowserRowSpacing(BrowserRowSpacing::Standard);

  // Restore Defaults saves Standard.
  setHistoryRowSpacing(BrowserRowSpacing::Standard);
  CHECK(savedValue(kSpacingKey) == QStringLiteral("standard"));
  CHECK(historyRowSpacing() == BrowserRowSpacing::Standard);
  CHECK(told == 3);

  // Standard saved over no choice (Restore Defaults on fresh settings): the
  // value written, the windows not told (nothing changed for them).
  QSettings().remove(kSpacingKey);
  setHistoryRowSpacing(BrowserRowSpacing::Standard);
  CHECK(savedValue(kSpacingKey) == QStringLiteral("standard"));
  CHECK(told == 3);

  // An unknown saved value is Standard.
  QSettings().setValue(kSpacingKey, QStringLiteral("tight"));
  CHECK(historyRowSpacing() == BrowserRowSpacing::Standard);
  QSettings().remove(kSpacingKey);

  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(kSpacingKey) == QStringLiteral("preferences"));
  QObject::disconnect(counting);
  QObject::disconnect(browserCounting);
}

// A tree with the Browser's row painting, as the History list sets it up:
// the icon size, a few rows with an icon and a name.
void fill(QTreeWidget& tree) {
  tree.setColumnCount(1);
  tree.setHeaderHidden(true);
  tree.setUniformRowHeights(true);
  tree.setIconSize(uiIconSize(18, 18));
  QPixmap pixmap(18, 18);
  pixmap.fill(Qt::darkGray);
  const QIcon icon(pixmap);
  for (const char* name : {"Sketch1", "Base", "Plane1", "Posts"}) {
    auto* row = new QTreeWidgetItem(&tree);
    row->setText(0, QString::fromLatin1(name));
    row->setIcon(0, icon);
  }
  new QTreeWidgetItem(tree.topLevelItem(3), QStringList{QStringLiteral("Post")});
  tree.expandAll();
}

int heightOf(QTreeWidget& tree) { return tree.visualItemRect(tree.topLevelItem(1)).height(); }

void delegateTests(ChromeStyle style) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    QTreeWidget history;
    QTreeWidget browser;
    QStyledItemDelegate* rows = browserRows::installDelegate(&history);
    QStyledItemDelegate* browserRowsDelegate = browserRows::installDelegate(&browser);
    fill(history);
    fill(browser);
    history.resize(240, 200);
    browser.resize(240, 200);
    history.show();
    browser.show();
    QCoreApplication::processEvents();

    const int standard = heightOf(history);
    const int browserStandard = heightOf(browser);
    CHECK(standard > 0);
    CHECK(standard == browserStandard);

    // Compact: lower, but the icon and the name whole.
    browserRows::setSpacing(rows, BrowserRowSpacing::Compact);
    history.doItemsLayout();
    QCoreApplication::processEvents();
    const int compact = heightOf(history);
    CHECK(compact < standard);
    const int least = std::max(history.iconSize().height(), QFontMetrics(history.font()).height());
    CHECK(compact >= least);
    // Every row the same height, a group's child too.
    CHECK(history.visualItemRect(history.topLevelItem(3)->child(0)).height() == compact);
    // The other tree's rows keep their own spacing.
    browser.doItemsLayout();
    QCoreApplication::processEvents();
    CHECK(heightOf(browser) == browserStandard);

    // Comfortable: higher.
    browserRows::setSpacing(rows, BrowserRowSpacing::Comfortable);
    history.doItemsLayout();
    QCoreApplication::processEvents();
    CHECK(heightOf(history) > standard);

    // Standard: as it was.
    browserRows::setSpacing(rows, BrowserRowSpacing::Standard);
    history.doItemsLayout();
    QCoreApplication::processEvents();
    CHECK(heightOf(history) == standard);

    // The Browser's delegate at Compact leaves the History list's rows.
    browserRows::setSpacing(browserRowsDelegate, BrowserRowSpacing::Compact);
    browser.doItemsLayout();
    history.doItemsLayout();
    QCoreApplication::processEvents();
    CHECK(heightOf(browser) < browserStandard);
    CHECK(heightOf(history) == standard);
  }
  setChromeStyle(was);
}

} // namespace

int historyRowSpacingTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("history_row_spacing"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();
  delegateTests(ChromeStyle::Floating);
  delegateTests(ChromeStyle::Docked);

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(historyRowSpacingTests);
