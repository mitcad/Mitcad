// SPDX-License-Identifier: MIT
// The Sketch Palettes' folding section headings in the Floating layout
// (mitcad#5526): a heading's look (arrow, tooltip, Tab, DemiBold), a click
// folding and unfolding its rows, the folded state kept per section for the
// next palette and after a restart (all open at first), and a section
// hidden and shown again keeping its fold.
#include "UnitTests.hpp"
#include "sketch/PaletteSections.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QSettings>
#include <QTemporaryDir>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "palette_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// A section as the palettes make it: the heading over its rows (`body`) in
// a column of `section`.
struct Made {
  QToolButton* heading = nullptr;
  QWidget* body = nullptr;
};

Made makeSection(QWidget& section, const QString& title, const QString& key) {
  auto* column = new QVBoxLayout(&section);
  auto* body = new QWidget;
  column->addWidget(body);
  QToolButton* heading = makeFoldingHeading(title, key, body);
  column->insertWidget(0, heading);
  return {heading, body};
}

// The settings file the app reads in a settings folder (QSettings's INI
// files of the user scope: <folder>/<organization>/<application>.ini).
QString settingsFile(const QString& folder) {
  return QDir(folder).filePath(QCoreApplication::organizationName() + QLatin1Char('/') +
                               QCoreApplication::applicationName() + QStringLiteral(".ini"));
}

// A restart with the same settings file: the file as saved, copied into a
// fresh folder that the settings are read from (QSettings keeps a file it
// has read in memory for the rest of the process).
void restart(const QString& from, const QString& to) {
  QSettings().sync();
  const QString copied = settingsFile(to);
  CHECK(QFileInfo::exists(settingsFile(from)));
  CHECK(QDir().mkpath(QFileInfo(copied).path()));
  CHECK(QFile::copy(settingsFile(from), copied));
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, to);
}

void foldTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("palette_sections"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir first;
  QTemporaryDir second;
  QTemporaryDir third;
  CHECK(first.isValid() && second.isValid() && third.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, first.path());

  // Open at first, with the look of a folding heading.
  CHECK(!paletteSectionFolded(QStringLiteral("settings")));
  CHECK(paletteSectionSetting(QStringLiteral("settings")) == QStringLiteral("sketchPalette/folded/settings"));
  QWidget holder;
  auto* section = new QWidget(&holder);
  const Made settings = makeSection(*section, QStringLiteral("Settings"), QStringLiteral("settings"));
  CHECK(settings.heading->objectName() == QStringLiteral("paletteSection_settings"));
  CHECK(settings.heading->text() == QStringLiteral("Settings"));
  CHECK(settings.heading->accessibleName() == QStringLiteral("Settings"));
  CHECK(settings.heading->toolTip() == QStringLiteral("Shows or hides Settings"));
  CHECK(settings.heading->isCheckable() && settings.heading->isChecked());
  CHECK(settings.heading->arrowType() == Qt::DownArrow);
  CHECK(settings.heading->focusPolicy() == Qt::TabFocus);
  CHECK(settings.heading->font().weight() == QFont::DemiBold);
  CHECK(!settings.body->isHidden());

  // A click folds it: its rows hidden, the arrow to the right, the state
  // saved for this section only.
  settings.heading->click();
  CHECK(!settings.heading->isChecked());
  CHECK(settings.body->isHidden());
  CHECK(settings.heading->arrowType() == Qt::RightArrow);
  CHECK(paletteSectionFolded(QStringLiteral("settings")));
  CHECK(!paletteSectionFolded(QStringLiteral("create")));

  // A section hidden and shown again (Auto constraint between drawing
  // tools, Create and Modify by the pins) keeps its fold.
  section->hide();
  section->show();
  CHECK(settings.body->isHidden());
  CHECK(!settings.heading->isChecked());

  // The next palette starts folded, also after a restart.
  {
    QWidget next;
    const Made again = makeSection(next, QStringLiteral("Settings"), QStringLiteral("settings"));
    CHECK(!again.heading->isChecked());
    CHECK(again.body->isHidden());
    CHECK(again.heading->arrowType() == Qt::RightArrow);
  }
  restart(first.path(), second.path());
  CHECK(paletteSectionFolded(QStringLiteral("settings")));
  {
    QWidget next;
    const Made restarted = makeSection(next, QStringLiteral("Settings"), QStringLiteral("settings"));
    CHECK(!restarted.heading->isChecked());
    CHECK(restarted.body->isHidden());
    // Unfolded: shown, and open again after a restart (the setting gone,
    // as at first).
    restarted.heading->click();
    CHECK(restarted.heading->isChecked());
    CHECK(!restarted.body->isHidden());
    CHECK(restarted.heading->arrowType() == Qt::DownArrow);
    CHECK(!QSettings().contains(paletteSectionSetting(QStringLiteral("settings"))));
  }
  // A folded list of the 3D Sketch Palette beside it: its own setting.
  setPaletteSectionFolded(QStringLiteral("sketch3dReferences"), true);
  restart(second.path(), third.path());
  CHECK(!paletteSectionFolded(QStringLiteral("settings")));
  CHECK(paletteSectionFolded(QStringLiteral("sketch3dReferences")));
  CHECK(!paletteSectionFolded(QStringLiteral("sketch3dRelations")));

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
}

} // namespace

int paletteSectionsTests() {
  failures = 0;
  foldTests();
  return failures;
}
MITCAD_UNIT_TEST(paletteSectionsTests);
