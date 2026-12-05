// SPDX-License-Identifier: MIT
// Preferences › Display › Origin planes › Names (mitcad#3284, GitHub
// mitcad/Mitcad#1088): a name of the user's own for each origin plane,
// none by default; kept in the application's settings
// (view/originPlaneNames/xy, .../xz, .../yz) and read back cleaned (trimmed,
// one line, at most kOriginPlaneNameMaxLength characters); an empty name
// removed from the settings. What a person sees takes the name, the
// built-in label without one: three different names change the three
// labels, clearing one brings back its built-in label, and the axes and the
// origin point keep theirs. Only the label changes: the planes' ids stay
// "xy", "xz" and "yz". A change is told to the windows once
// (OriginPlaneNamesNotifier), an unchanged save not at all.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Selection.hpp"
#include "view/OriginPlaneNames.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "origin_plane_names.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The settings of a test of its own (the application's QSettings), put back
// as they were when it ends, so that the other tests see no names.
class OwnSettings {
public:
  explicit OwnSettings(const QString& path)
      : m_organization(QCoreApplication::organizationName()), m_application(QCoreApplication::applicationName()),
        m_format(QSettings::defaultFormat()) {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadOriginPlaneNamesTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadOriginPlaneNamesTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, path);
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  ~OwnSettings() {
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    QCoreApplication::setOrganizationName(m_organization);
    QCoreApplication::setApplicationName(m_application);
    QSettings::setDefaultFormat(m_format);
  }
  OwnSettings(const OwnSettings&) = delete;
  OwnSettings& operator=(const OwnSettings&) = delete;

private:
  QString m_organization;
  QString m_application;
  QSettings::Format m_format;
};

} // namespace

int originPlaneNamesTests() {
  using mitcad::OriginPlaneNames;
  QTemporaryDir directory;
  CHECK(directory.isValid());

  // The planes' ids in the Browser's order; the axes and the point are none.
  CHECK(mitcad::originPlaneIds() == QStringList({QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")}));
  CHECK(mitcad::isOriginPlaneId(QStringLiteral("xz")));
  CHECK(!mitcad::isOriginPlaneId(QStringLiteral("x")));
  CHECK(!mitcad::isOriginPlaneId(QStringLiteral("origin")));
  CHECK(!mitcad::isOriginPlaneId(QStringLiteral("F3")));

  {
    QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
    // No names by default.
    const OriginPlaneNames defaults = OriginPlaneNames::load(settings);
    CHECK(defaults == OriginPlaneNames());
    CHECK(!defaults.any());
    CHECK(defaults.describe() == QStringLiteral("XY built-in, XZ built-in, YZ built-in"));

    // Kept and read back under their keys.
    OriginPlaneNames chosen;
    chosen.set(QStringLiteral("xy"), QStringLiteral("Top"));
    chosen.set(QStringLiteral("xz"), QStringLiteral("Front"));
    chosen.set(QStringLiteral("yz"), QStringLiteral("Right"));
    chosen.set(QStringLiteral("x"), QStringLiteral("Axis")); // no plane: nothing
    CHECK(chosen.any());
    CHECK(chosen.of(QStringLiteral("xy")) == QStringLiteral("Top"));
    CHECK(chosen.of(QStringLiteral("xz")) == QStringLiteral("Front"));
    CHECK(chosen.of(QStringLiteral("yz")) == QStringLiteral("Right"));
    CHECK(chosen.of(QStringLiteral("x")).isEmpty());
    chosen.save(settings);
    settings.sync();
    CHECK(settings.value(QStringLiteral("view/originPlaneNames/xy")).toString() == QStringLiteral("Top"));
    CHECK(settings.value(QStringLiteral("view/originPlaneNames/xz")).toString() == QStringLiteral("Front"));
    CHECK(settings.value(QStringLiteral("view/originPlaneNames/yz")).toString() == QStringLiteral("Right"));
    CHECK(OriginPlaneNames::load(settings) == chosen);
    CHECK(chosen.describe() == QStringLiteral("XY Top, XZ Front, YZ Right"));

    // A name cleared is removed, the others stay.
    chosen.set(QStringLiteral("xz"), QStringLiteral("   "));
    CHECK(chosen.of(QStringLiteral("xz")).isEmpty());
    chosen.save(settings);
    settings.sync();
    CHECK(!settings.contains(QStringLiteral("view/originPlaneNames/xz")));
    CHECK(OriginPlaneNames::load(settings) == chosen);
    CHECK(chosen.describe() == QStringLiteral("XY Top, XZ built-in, YZ Right"));

    // Read back cleaned, whatever the file holds: trimmed, on one line, cut
    // at the longest name kept.
    settings.setValue(QStringLiteral("view/originPlaneNames/xy"), QStringLiteral("  Top\nplane\t "));
    settings.setValue(QStringLiteral("view/originPlaneNames/yz"), QString(200, QLatin1Char('r')));
    settings.sync();
    const OriginPlaneNames read = OriginPlaneNames::load(settings);
    CHECK(read.of(QStringLiteral("xy")) == QStringLiteral("Top plane"));
    CHECK(read.of(QStringLiteral("yz")) == QString(mitcad::kOriginPlaneNameMaxLength, QLatin1Char('r')));
    CHECK(OriginPlaneNames::clean(QStringLiteral(" Front ")) == QStringLiteral("Front"));
  }

  // The application's settings: what a person sees.
  {
    const OwnSettings own(directory.filePath(QStringLiteral("application")));
    int told = 0;
    const QMetaObject::Connection connection =
        QObject::connect(&mitcad::OriginPlaneNamesNotifier::instance(), &mitcad::OriginPlaneNamesNotifier::changed,
                         [&told] { ++told; });
    using mitcad::originPlaneLabel;
    using mitcad::pickListText;
    using mitcad::SelectionItem;
    using mitcad::SelectKind;
    mitcad::DocumentSnapshot snapshot; // an empty design
    const auto picked = [](const char* owner, SelectKind kind) {
      SelectionItem item;
      item.kind = kind;
      item.owner = QString::fromLatin1(owner);
      return item;
    };

    // No names: the built-in labels.
    CHECK(mitcad::savedOriginPlaneNames() == OriginPlaneNames());
    CHECK(originPlaneLabel(QStringLiteral("xy"), QStringLiteral("XY")) == QStringLiteral("XY"));
    CHECK(pickListText(picked("xy", SelectKind::Plane), snapshot) == QStringLiteral("Origin: XY"));
    CHECK(!mitcad::saveOriginPlaneNames(OriginPlaneNames()));
    CHECK(told == 0);

    // Three different names change the three labels; the axes and the point
    // keep theirs.
    OriginPlaneNames names;
    names.set(QStringLiteral("xy"), QStringLiteral("Top"));
    names.set(QStringLiteral("xz"), QStringLiteral(" Front "));
    names.set(QStringLiteral("yz"), QStringLiteral("Right"));
    CHECK(mitcad::saveOriginPlaneNames(names));
    CHECK(told == 1);
    CHECK(!mitcad::saveOriginPlaneNames(names)); // already so
    CHECK(told == 1);
    CHECK(QSettings().value(QStringLiteral("view/originPlaneNames/xz")).toString() == QStringLiteral("Front"));
    CHECK(originPlaneLabel(QStringLiteral("xy"), QStringLiteral("XY")) == QStringLiteral("Top"));
    CHECK(originPlaneLabel(QStringLiteral("xz"), QStringLiteral("XZ")) == QStringLiteral("Front"));
    CHECK(originPlaneLabel(QStringLiteral("yz"), QStringLiteral("YZ")) == QStringLiteral("Right"));
    CHECK(originPlaneLabel(QStringLiteral("x"), QStringLiteral("X")) == QStringLiteral("X"));
    CHECK(originPlaneLabel(QStringLiteral("origin"), QStringLiteral("O")) == QStringLiteral("O"));
    CHECK(pickListText(picked("xy", SelectKind::Plane), snapshot) == QStringLiteral("Origin: Top"));
    CHECK(pickListText(picked("xz", SelectKind::Plane), snapshot) == QStringLiteral("Origin: Front"));
    CHECK(pickListText(picked("yz", SelectKind::Plane), snapshot) == QStringLiteral("Origin: Right"));
    CHECK(pickListText(picked("z", SelectKind::Axis), snapshot) == QStringLiteral("Origin: Z"));
    // The pick itself is the plane's id, whatever its name.
    CHECK(picked("xy", SelectKind::Plane).owner == QStringLiteral("xy"));

    // Clearing one brings back its built-in label, the others stay.
    names.set(QStringLiteral("xz"), QString());
    CHECK(mitcad::saveOriginPlaneNames(names));
    CHECK(told == 2);
    CHECK(!QSettings().contains(QStringLiteral("view/originPlaneNames/xz")));
    CHECK(originPlaneLabel(QStringLiteral("xz"), QStringLiteral("XZ")) == QStringLiteral("XZ"));
    CHECK(pickListText(picked("xz", SelectKind::Plane), snapshot) == QStringLiteral("Origin: XZ"));
    CHECK(originPlaneLabel(QStringLiteral("xy"), QStringLiteral("XY")) == QStringLiteral("Top"));
    CHECK(originPlaneLabel(QStringLiteral("yz"), QStringLiteral("YZ")) == QStringLiteral("Right"));

    // Kept for the next start: read again from the settings.
    CHECK(OriginPlaneNames::load(QSettings()) == names);

    // Restore Defaults' state: none.
    CHECK(mitcad::saveOriginPlaneNames(OriginPlaneNames()));
    CHECK(told == 3);
    CHECK(pickListText(picked("xy", SelectKind::Plane), snapshot) == QStringLiteral("Origin: XY"));
    QObject::disconnect(connection);
  }
  return failures;
}
MITCAD_UNIT_TEST(originPlaneNamesTests);
