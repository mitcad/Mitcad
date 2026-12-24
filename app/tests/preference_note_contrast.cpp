// SPDX-License-Identifier: MIT
// The notes of Preferences can be read in the light and the dark theme
// (mitcad#6413; docs/ui/window.md: text at least 4.5:1). A disabled label's
// text is far below that, and so can a platform's placeholder text be:
//   1. the Settings window's note that a change was saved, with the row of
//      icons and with the page list, and the search field's No setting
//      matches, as the widgets show them;
//   2. every label in the sources of Preferences' pages (they are built
//      inside the application's windows, which this test does not have):
//      none is disabled or in the placeholder text's color, and a label in a
//      theme color has at least 4.5:1 on the page;
//   3. the check of the sources finds each of those faults in a sample.
// The Extrude page's note (view/PreferencePages.cpp) is mitcad#6407's, whose
// test preference_contrast measures it on the page.
#include "UnitTests.hpp"
#include "framework/PreferencesSearch.hpp"
#include "framework/SettingsWindow.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <initializer_list>

#include <QApplication>
#include <QColor>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QLabel>
#include <QListWidget>
#include <QPalette>
#include <QRegularExpression>
#include <QRegularExpressionMatch>
#include <QRegularExpressionMatchIterator>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "preference_note_contrast.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

constexpr double kTextContrast = 4.5;

QString themeName(bool dark) { return dark ? QStringLiteral("dark theme") : QStringLiteral("light theme"); }

// Item 1: `note`, on a surface of the color `surface`.
void checkNote(const QLabel* note, const QColor& surface, const QString& name, bool dark, int line) {
  const QString what = QStringLiteral("%1, %2").arg(name, themeName(dark));
  check(note != nullptr, what + QStringLiteral(": is there"), line);
  if (note == nullptr) {
    return;
  }
  check(note->isEnabled(), what + QStringLiteral(": is not a disabled label"), line);
  static const QRegularExpression color(QStringLiteral("color:\\s*(#[0-9a-fA-F]{6})"));
  const QRegularExpressionMatch match = color.match(note->styleSheet());
  check(match.hasMatch(), what + QStringLiteral(": has a theme color"), line);
  if (!match.hasMatch()) {
    return;
  }
  const QColor ink(match.captured(1));
  check(ink == themeColor(ColorRole::TextSecondary, dark), what + QStringLiteral(": is in the secondary text's color"),
        line);
  const double ratio = contrastRatio(ink, surface);
  check(ratio >= kTextContrast,
        QStringLiteral("%1: %2 on %3 has %4:1").arg(what, ink.name(), surface.name()).arg(ratio, 0, 'f', 2), line);
}

void widgetTests(bool dark) {
  const QPalette before = QApplication::palette();
  QApplication::setPalette(themePalette(dark));
  for (const SettingsWindow::Selector selector :
       {SettingsWindow::Selector::IconRow, SettingsWindow::Selector::PageList}) {
    SettingsWindow window(nullptr, selector);
    window.noteSaved();
    checkNote(window.findChild<QLabel*>(QStringLiteral("settingsSavedNote")),
              window.palette().color(QPalette::Active, QPalette::Window), QStringLiteral("the saved note"), dark,
              __LINE__);
  }
  QListWidget list;
  list.addItem(QStringLiteral("General"));
  QWidget page;
  PreferencesSearchField field(&list, [](int) {});
  field.resize(600, 30);
  field.addPage(&page, QStringLiteral("General"), {});
  field.setText(QStringLiteral("zzz"));
  const auto* noMatch = field.findChild<QLabel*>(QStringLiteral("preferencesSearchNoMatch"));
  check(noMatch != nullptr && !noMatch->isHidden(), QStringLiteral("nothing matches, and the field says so"), __LINE__);
  checkNote(noMatch, field.palette().color(QPalette::Active, QPalette::Base),
            QStringLiteral("the search field's note"), dark, __LINE__);
  QApplication::setPalette(before);
}

// The faults of the labels `source` makes, a line each; `colored` counts the
// ones in a theme color.
QStringList labelFaults(const QString& source, int* colored = nullptr) {
  QStringList faults;
  static const QRegularExpression made(QStringLiteral("\\b(\\w+)\\s*=\\s*new\\s+QLabel\\b"));
  QSet<QString> labels;
  for (QRegularExpressionMatchIterator it = made.globalMatch(source); it.hasNext();) {
    labels.insert(it.next().captured(1));
  }
  static const QRegularExpression disabled(
      QStringLiteral("\\b(\\w+)->(?:setEnabled\\(\\s*false\\s*\\)|setDisabled\\(\\s*true\\s*\\))"));
  for (QRegularExpressionMatchIterator it = disabled.globalMatch(source); it.hasNext();) {
    const QString name = it.next().captured(1);
    if (labels.contains(name)) {
      faults << QStringLiteral("%1 is a disabled label").arg(name);
    }
  }
  // Its color is the platform's: about 4.0:1 in a light one (mitcad#6407).
  static const QRegularExpression placeholder(
      QStringLiteral("\\b(\\w+)->setForegroundRole\\(\\s*QPalette::PlaceholderText\\s*\\)"));
  for (QRegularExpressionMatchIterator it = placeholder.globalMatch(source); it.hasNext();) {
    const QString name = it.next().captured(1);
    if (labels.contains(name)) {
      faults << QStringLiteral("%1 has the placeholder text's color").arg(name);
    }
  }
  static const QRegularExpression inRole(
      QStringLiteral("\\bsetRoleStyleSheet\\(\\s*(\\w+)\\s*,\\s*ColorRole::(\\w+)"));
  for (QRegularExpressionMatchIterator it = inRole.globalMatch(source); it.hasNext();) {
    const QRegularExpressionMatch match = it.next();
    if (!labels.contains(match.captured(1))) {
      continue;
    }
    if (colored != nullptr) {
      ++*colored;
    }
    for (const ColorRole role : allColorRoles()) {
      if (colorRoleName(role) != match.captured(2)) {
        continue;
      }
      for (const bool dark : {false, true}) {
        const double ratio = contrastRatio(themeColor(role, dark), themeColor(ColorRole::Surface, dark));
        if (ratio < kTextContrast) {
          faults << QStringLiteral("%1 in %2 has %3:1, %4")
                        .arg(match.captured(1), match.captured(2))
                        .arg(ratio, 0, 'f', 2)
                        .arg(themeName(dark));
        }
      }
    }
  }
  return faults;
}

// Item 2: the sources of Preferences' pages, those with Preference in their
// names and the others that make a page or a part of one.
QStringList pageSources() {
  const QString app = QStringLiteral(MITCAD_TEST_APP_SOURCES);
  QStringList files;
  for (const char* name : {"view/ViewController.cpp", "framework/SettingsWindow.cpp", "cloud/CloudLinks.cpp",
                           "cloud/SettingLocks.cpp", "files/Print3d.cpp", "library/MyPartNumbers.cpp",
                           "mcp/AgentFolders.cpp", "sketch/FontFiles.cpp"}) {
    files << app + QLatin1Char('/') + QLatin1String(name);
  }
  QDirIterator it(app, {QStringLiteral("*Preference*.cpp")}, QDir::Files, QDirIterator::Subdirectories);
  while (it.hasNext()) {
    const QString path = it.next();
    // The filter ignores case, so it also finds unit tests, this one with
    // its samples of the faults among them: they are no pages.
    if (path.startsWith(app + QLatin1String("/tests/"))) {
      continue;
    }
    // The Extrude page's note: preference_contrast's (mitcad#6407).
    if (QFileInfo(path).fileName() != QLatin1String("PreferencePages.cpp")) {
      files << path;
    }
  }
  return files;
}

void sourceTests() {
  int coloredInView = 0;
  int withPreferenceInName = 0;
  for (const QString& path : pageSources()) {
    const QString name = QFileInfo(path).fileName();
    QFile file(path);
    const bool opened = file.open(QIODevice::ReadOnly | QIODevice::Text);
    check(opened, QStringLiteral("%1 is read").arg(name), __LINE__);
    if (!opened) {
      continue;
    }
    withPreferenceInName += name.contains(QLatin1String("Preference")) ? 1 : 0;
    int colored = 0;
    for (const QString& fault : labelFaults(QString::fromUtf8(file.readAll()), &colored)) {
      check(false, QStringLiteral("%1: %2").arg(name, fault), __LINE__);
    }
    if (name == QLatin1String("ViewController.cpp")) {
      coloredInView = colored;
    }
  }
  check(withPreferenceInName > 0, QStringLiteral("the sources named after Preferences are found"), __LINE__);
  // The interface size's, the font's, the render device's, the Browser
  // background's and the native macOS interface's.
  check(coloredInView >= 5, QStringLiteral("the notes of ViewController.cpp are found: %1").arg(coloredInView),
        __LINE__);
}

// Item 3.
void sampleTests() {
  const QString label = QStringLiteral("auto* note = new QLabel(tr(\"Text\"));\n");
  const auto faultsWith = [&label](const char* line) { return labelFaults(label + QLatin1String(line)).size(); };
  check(faultsWith("setRoleStyleSheet(note, ColorRole::TextSecondary);") == 0,
        QStringLiteral("a note in the secondary text's color is right"), __LINE__);
  check(faultsWith("note->setEnabled(false);") == 1, QStringLiteral("a disabled note is found"), __LINE__);
  check(faultsWith("note->setDisabled(true);") == 1, QStringLiteral("a note disabled the other way is found"),
        __LINE__);
  check(faultsWith("note->setForegroundRole(QPalette::PlaceholderText);") == 1,
        QStringLiteral("a note in the placeholder text's color is found"), __LINE__);
  // The page's own color: 1:1 in both themes.
  check(faultsWith("setRoleStyleSheet(note, ColorRole::Surface);") == 2,
        QStringLiteral("a note too faint in both themes is found"), __LINE__);
  check(faultsWith("button->setEnabled(false);") == 0, QStringLiteral("a disabled button is no note"), __LINE__);
}

} // namespace

int preferenceNoteContrastTests() {
  failures = 0;
  widgetTests(false);
  widgetTests(true);
  sourceTests();
  sampleTests();
  return failures;
}
MITCAD_UNIT_TEST(preferenceNoteContrastTests);
