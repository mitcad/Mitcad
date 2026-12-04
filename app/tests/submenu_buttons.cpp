// SPDX-License-Identifier: MIT
// A submenu's toolbar button hidden and shown again (mitcad#3198, GitHub
// #1108): the user layer's submenuButtons keep a submenu's choice (Hidden:
// no split or menu button; Menu: a menu button where its commands give it
// none) without touching its commands, which stay in the group's menu; the
// choice is read back as written (a restart), a layer saved before it
// keeps its other choices, a value this version does not know is left out,
// and Reset Toolbar drops the tab's choices only. The shipped layout's
// Lines and Rectangles are submenus of several commands with a split
// button.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "submenu_buttons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;
using Choice = mitcad::LayoutUserLayer::SubmenuButton;

const QString kLines = QStringLiteral("SKETCH/CREATE/Lines");
const QString kRectangles = QStringLiteral("SKETCH/CREATE/Rectangles");
const QString kPattern = QStringLiteral("SOLID/CREATE/Pattern");
const QString kLine = QStringLiteral("sketch.line");
const QString kMidpointLine = QStringLiteral("sketch.line_midpoint");

// The command ids of a place, in order, and those with a button.
QStringList idsOf(const std::vector<LayoutEntry>* entries, bool buttons = false) {
  QStringList ids;
  if (entries != nullptr) {
    for (const LayoutEntry& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Command && (!buttons || entry.button)) {
        ids.append(entry.id);
      }
    }
  }
  return ids;
}

LayoutUserLayer readBack(const LayoutUserLayer& layer) {
  QString error;
  const QByteArray text = QJsonDocument(layer.toJson()).toJson();
  const LayoutUserLayer read = LayoutUserLayer::fromJson(QJsonDocument::fromJson(text).object(), &error);
  CHECK(error.isEmpty());
  return read;
}

void defaultTests(const CommandLayout& defaults) {
  // Lines and Rectangles: several commands, the first one the split
  // button's default.
  CHECK(idsOf(defaults.entries(kLines)) == (QStringList{kLine, kMidpointLine}));
  CHECK(idsOf(defaults.entries(kLines), true) == QStringList{kLine});
  CHECK(idsOf(defaults.entries(kRectangles)).size() > 1);
  CHECK(idsOf(defaults.entries(kRectangles), true) == QStringList{QStringLiteral("sketch.rectangle")});
}

void layerTests(const CommandLayout& defaults) {
  LayoutUserLayer layer;
  CHECK(layer.submenuButton(kLines) == Choice::Default);
  // The ticket's case: Line's button removed (a menu button), then the
  // submenu's button hidden. Its commands stay where they are.
  layer.setButtonShown(defaults, kLines, kLine, false);
  layer.setSubmenuButton(kLines, Choice::Hidden);
  CHECK(!layer.isEmpty());
  CHECK(layer.submenuButton(kLines) == Choice::Hidden);
  CHECK(layer.buttonRemoved(defaults, kLines, kLine));
  const CommandLayout applied = layer.applied(defaults);
  CHECK(idsOf(applied.entries(kLines)) == (QStringList{kLine, kMidpointLine}));
  CHECK(idsOf(applied.entries(kLines), true).isEmpty());
  // Rectangles hidden with its split button kept: shown again, the split
  // button comes back as it was.
  layer.setSubmenuButton(kRectangles, Choice::Hidden);
  CHECK(idsOf(layer.applied(defaults).entries(kRectangles), true) == QStringList{QStringLiteral("sketch.rectangle")});
  layer.setSubmenuButton(kRectangles, Choice::Default);
  CHECK(!layer.submenuButtons.contains(kRectangles));
  // A menu button chosen for a submenu without a split button.
  layer.setSubmenuButton(kPattern, Choice::Menu);

  // Read back as written: a restart, Export and Import Settings.
  const QJsonObject json = layer.toJson();
  const QJsonObject submenus = json.value(QStringLiteral("submenuButtons")).toObject();
  CHECK(submenus.value(kLines).toString() == QStringLiteral("hidden"));
  CHECK(submenus.value(kPattern).toString() == QStringLiteral("menu"));
  CHECK(!submenus.contains(kRectangles));
  const LayoutUserLayer read = readBack(layer);
  CHECK(read.submenuButtons == layer.submenuButtons);
  CHECK(read.buttonRemoved(defaults, kLines, kLine));

  // Showing the submenu's button again leaves its menu button as before.
  LayoutUserLayer shown = read;
  shown.setSubmenuButton(kLines, Choice::Default);
  CHECK(shown.submenuButton(kLines) == Choice::Default);
  CHECK(shown.buttonRemoved(defaults, kLines, kLine));
  CHECK(!readBack(shown).toJson().value(QStringLiteral("submenuButtons")).toObject().contains(kLines));

  // A layer without choices writes no key; one saved before them keeps its
  // other choices; an unknown value is left out.
  CHECK(!LayoutUserLayer().toJson().contains(QStringLiteral("submenuButtons")));
  QString error;
  const LayoutUserLayer earlier = LayoutUserLayer::fromJson(
      QJsonDocument::fromJson(QByteArrayLiteral(
                                  R"({"version": 3, "changes": [{"op": "button", "place": "SKETCH/CREATE/Lines",
                                  "id": "sketch.line", "on": false}], "hiddenGroups": ["SKETCH/INSERT"]})"))
          .object(),
      &error);
  CHECK(error.isEmpty());
  CHECK(earlier.submenuButtons.isEmpty());
  CHECK(earlier.buttonRemoved(defaults, kLines, kLine));
  CHECK(earlier.hiddenGroups == QStringList{QStringLiteral("SKETCH/INSERT")});
  const LayoutUserLayer unknown = LayoutUserLayer::fromJson(
      QJsonDocument::fromJson(QByteArrayLiteral(
                                  R"({"version": 3, "changes": [], "submenuButtons":
                                  {"SKETCH/CREATE/Lines": "sideways", "SKETCH/CREATE/Arcs": "hidden"}})"))
          .object(),
      &error);
  CHECK(error.isEmpty());
  CHECK(unknown.submenuButton(kLines) == Choice::Default);
  CHECK(unknown.submenuButton(QStringLiteral("SKETCH/CREATE/Arcs")) == Choice::Hidden);

  // Reset Toolbar of SKETCH: its choices go, SOLID's stays.
  LayoutUserLayer reset = read;
  reset.resetTab(QStringLiteral("SKETCH"));
  CHECK(reset.submenuButton(kLines) == Choice::Default);
  CHECK(!reset.buttonRemoved(defaults, kLines, kLine));
  CHECK(reset.submenuButton(kPattern) == Choice::Menu);
  reset.resetTab(QStringLiteral("SOLID"));
  CHECK(reset.isEmpty());
}

void storeTests() {
  QSettings().remove(CommandLayoutStore::settingsKey());
  {
    CommandLayoutStore store;
    LayoutUserLayer layer = store.userLayer();
    layer.setButtonShown(store.defaults(), kLines, kLine, false);
    layer.setSubmenuButton(kLines, Choice::Hidden);
    layer.setSubmenuButton(kRectangles, Choice::Hidden);
    store.setUserLayer(layer);
    CHECK(store.userLayer().submenuButton(kLines) == Choice::Hidden);
  }
  // A restart: still hidden, the commands still in the submenu.
  CommandLayoutStore again;
  CHECK(again.notice().isEmpty());
  CHECK(again.userLayer().submenuButton(kLines) == Choice::Hidden);
  CHECK(again.userLayer().submenuButton(kRectangles) == Choice::Hidden);
  CHECK(idsOf(again.layout().entries(kLines)) == (QStringList{kLine, kMidpointLine}));
  CHECK(idsOf(again.layout().entries(kRectangles), true) == QStringList{QStringLiteral("sketch.rectangle")});
  // Reset Toolbar of SKETCH: the default again, also after a restart.
  LayoutUserLayer layer = again.userLayer();
  layer.resetTab(QStringLiteral("SKETCH"));
  again.setUserLayer(layer);
  CommandLayoutStore third;
  CHECK(third.userLayer().submenuButtons.isEmpty());
  CHECK(idsOf(third.layout().entries(kLines), true) == QStringList{kLine});
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int submenuButtonsTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("submenu_buttons"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  {
    // The shipped layout (the resource of command_layout.cmake).
    const CommandLayoutStore store;
    CHECK(store.notice().isEmpty());
    defaultTests(store.defaults());
    layerTests(store.defaults());
  }
  storeTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(submenuButtonsTests);
