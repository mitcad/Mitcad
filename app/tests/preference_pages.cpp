// SPDX-License-Identifier: MIT
// The pages of Preferences (mitcad#5812, view/PreferencePages): every page
// in a group with an icon and a line, every section on a page, every row of
// the placement table on a page's section; the old page ids open the page
// that holds the setting asked for; the rows of test forms as
// ViewController::showPreferences builds them go to their pages and
// sections, a row with several settings side by side split at the gaps
// between them, a row of only a note with the row before it; the page list
// tells its groups' headings from its pages; no text of the application's
// sources names the General page for a setting of another page
// (mitcad#6454).
#include "UnitTests.hpp"
#include "framework/PreferencesPageList.hpp"
#include "view/PreferencePages.hpp"

#include <cstdio>
#include <set>
#include <string>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDirIterator>
#include <QFile>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QRegularExpression>
#include <QSpinBox>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "preference_pages.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

bool hasSection(const char* page, const char* title) {
  for (const PreferenceSection& section : preferenceSections()) {
    if (QLatin1String(section.page) == QLatin1String(page) && QLatin1String(section.title) == QLatin1String(title)) {
      return true;
    }
  }
  return false;
}

void tableTests() {
  std::set<std::string> groups;
  for (const PreferenceGroup& group : preferenceGroups()) {
    CHECK(groups.insert(group.id).second);
  }
  CHECK(groups.size() == 5);
  // Each page once, in a group, with an icon and its line; the pages of a
  // group together, in the groups' order.
  std::set<std::string> ids;
  std::string lastGroup;
  std::set<std::string> groupsDone;
  for (const PreferencePage& page : allPreferencePages()) {
    CHECK(ids.insert(page.id).second);
    CHECK(groups.count(page.group) == 1);
    CHECK(QLatin1String(page.icon).size() > 0);
    CHECK(QLatin1String(page.description).size() > 0);
    if (lastGroup != page.group) {
      CHECK(groupsDone.insert(page.group).second);
      lastGroup = page.group;
    }
  }
  for (const char* id : {"appearance", "view3d", "browser", "graphics", "general", "design", "sketch", "assembly",
                         "drawings", "print", "extrude", "selection_card", "files", "cloud", "cache", "textures",
                         "fonts", "suppliers", "navigation", "mitcad_cloud", "sync", "links", "agents",
                         "updates", "diagnostics"}) {
    CHECK(findPreferencePage(QLatin1String(id)) != nullptr);
  }
  // Display is no page; its id opens one (below).
  CHECK(findPreferencePage(QStringLiteral("display")) == nullptr);
  CHECK(QLatin1String(allPreferencePages().front().id) == QLatin1String("appearance"));
  CHECK(QLatin1String(allPreferencePages().back().id) == QLatin1String("diagnostics"));
  // Without MitCad Cloud, its pages are not shown.
  const std::vector<PreferencePage> shown = preferencePagesShown(false);
  CHECK(shown.size() + 3 == allPreferencePages().size());
  for (const PreferencePage& page : shown) {
    CHECK(QLatin1String(page.id) != QLatin1String("mitcad_cloud") && QLatin1String(page.id) != QLatin1String("sync") &&
          QLatin1String(page.id) != QLatin1String("links"));
  }
  CHECK(preferencePagesShown(true).size() == allPreferencePages().size());

  for (const PreferenceSection& section : preferenceSections()) {
    CHECK(findPreferencePage(QLatin1String(section.page)) != nullptr);
  }
  // Each row's key once, on a section of its page.
  std::set<std::string> keys;
  for (const PreferenceRowPlace& place : preferenceRowPlaces()) {
    CHECK(keys.insert(place.key).second);
    CHECK(hasSection(place.page, place.section));
  }
  for (const PreferencePageAlias& alias : preferencePageAliases()) {
    CHECK(!alias.pages.empty());
    for (const char* page : alias.pages) {
      CHECK(findPreferencePage(QLatin1String(page)) != nullptr);
    }
  }

  // The rows the ticket names, where it puts them.
  CHECK(preferencePageOfRow(QStringLiteral("preferencesExtrudeStart")) == QStringLiteral("extrude"));
  CHECK(preferencePageOfRow(QStringLiteral("extrudeDropDowns")) == QStringLiteral("extrude"));
  CHECK(preferencePageOfRow(QStringLiteral("selectionCardFields")) == QStringLiteral("selection_card"));
  CHECK(preferencePageOfRow(QStringLiteral("preferencesDefaultDistance")) == QStringLiteral("design"));
  CHECK(preferencePageOfRow(QStringLiteral("sketchPenPointer")) == QStringLiteral("sketch"));
  CHECK(preferencePageOfRow(QStringLiteral("sketchPrecisionCross")) == QStringLiteral("sketch"));
  CHECK(preferencePageOfRow(QStringLiteral("classicDraftSelection")) == QStringLiteral("drawings"));
  CHECK(preferencePageOfRow(QStringLiteral("renderDevice")) == QStringLiteral("graphics"));
  CHECK(preferencePageOfRow(QStringLiteral("simulationGpu")) == QStringLiteral("graphics"));
  CHECK(preferencePageOfRow(QStringLiteral("simulationGlyphs")) == QStringLiteral("graphics")); // mitcad#6728
  CHECK(preferencePageOfRow(QStringLiteral("preferencesTheme")) == QStringLiteral("appearance"));
  CHECK(preferencePageOfRow(QStringLiteral("preferencesCamera")) == QStringLiteral("view3d"));
  CHECK(preferencePageOfRow(QStringLiteral("timelinePresentation")) == QStringLiteral("browser"));
  CHECK(preferencePageOfRow(QStringLiteral("timelineDragOut")) == QStringLiteral("browser")); // mitcad#6989
  CHECK(preferencePageOfRow(QStringLiteral("lockDesigns")) == QStringLiteral("files"));
  CHECK(preferencePageOfRow(QStringLiteral("idleMinutes")) == QStringLiteral("files")); // mitcad#6378
  CHECK(preferencePageOfRow(QStringLiteral("preferencesLanguage")) == QStringLiteral("general"));
  // Ground first component stands beside Default design preset (mitcad#6108).
  CHECK(preferencePageOfRow(QStringLiteral("groundFirstComponent")) == QStringLiteral("design"));
  CHECK(preferencePageOfRow(QStringLiteral("newDesignPreset")) == QStringLiteral("design"));
  CHECK(preferencePageOfRow(QStringLiteral("newDesignMaterial")) == QStringLiteral("design")); // mitcad#6570
  CHECK(preferencePageKeywords(*findPreferencePage(QStringLiteral("design")))
            .contains(QStringLiteral("default material")));
  CHECK(preferencePageKeywords(*findPreferencePage(QStringLiteral("design"))).contains(QStringLiteral("grounded")));
  CHECK(preferencePageOfRow(QStringLiteral("noSuchSetting")).isEmpty());

  // Old ids: the page that holds the setting asked for, else the first.
  CHECK(resolvePreferencePage(QStringLiteral("display")) == QStringLiteral("appearance"));
  CHECK(resolvePreferencePage(QStringLiteral("display"), QStringLiteral("preferencesSmallCircles")) ==
        QStringLiteral("view3d"));
  CHECK(resolvePreferencePage(QStringLiteral("display"), QStringLiteral("selectionCardFields")) ==
        QStringLiteral("selection_card"));
  CHECK(resolvePreferencePage(QStringLiteral("general")) == QStringLiteral("general"));
  CHECK(resolvePreferencePage(QStringLiteral("general"), QStringLiteral("preferencesExtrudeStart")) ==
        QStringLiteral("extrude"));
  CHECK(resolvePreferencePage(QStringLiteral("general"), QStringLiteral("temperatureUnit")) ==
        QStringLiteral("design"));
  CHECK(resolvePreferencePage(QStringLiteral("sketch"), QStringLiteral("showProfilesOnOpen")) ==
        QStringLiteral("sketch"));
  CHECK(resolvePreferencePage(QStringLiteral("navigation")) == QStringLiteral("navigation"));
  CHECK(resolvePreferencePage(QStringLiteral("no_such_page")).isEmpty());

  // The command search finds the pages that hold an old page's settings by
  // its name.
  for (const char* id : {"appearance", "view3d", "browser", "graphics", "drawings", "selection_card"}) {
    CHECK(preferencePageKeywords(*findPreferencePage(QLatin1String(id))).contains(QStringLiteral("display")));
  }
  CHECK(preferencePageKeywords(*findPreferencePage(QStringLiteral("files"))).contains(QStringLiteral("general")));
  CHECK(preferencePageKeywords(*findPreferencePage(QStringLiteral("appearance")))
            .contains(QStringLiteral("quick access toolbar")));
  CHECK(!preferencePageNote(QStringLiteral("extrude")).isEmpty());
  CHECK(preferencePageNote(QStringLiteral("general")).isEmpty());
}

// The page body of `widget`, or nullptr.
QWidget* bodyOf(const QWidget* widget, const QHash<QString, QWidget*>& bodies) {
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    for (auto it = bodies.constBegin(); it != bodies.constEnd(); ++it) {
      if (it.value() == at) {
        return it.value();
      }
    }
  }
  return nullptr;
}

// The section box `widget` is in.
QGroupBox* sectionOf(const QWidget* widget) {
  for (QWidget* at = widget != nullptr ? widget->parentWidget() : nullptr; at != nullptr; at = at->parentWidget()) {
    if (auto* box = qobject_cast<QGroupBox*>(at); box != nullptr && box->property("preferencesSection").toBool()) {
      return box;
    }
  }
  return nullptr;
}

void composeTests(bool pane) {
  // The form "general": a check box row without a name, found by its text.
  auto* general = new QGroupBox(QStringLiteral("General"));
  auto* generalForm = new QFormLayout(general);
  auto* language = new QComboBox;
  language->setObjectName(QStringLiteral("preferencesLanguage"));
  generalForm->addRow(QStringLiteral("&Language:"), language);
  auto* autosave = new QCheckBox(QStringLiteral("&Save recovery data every"));
  auto* minutes = new QSpinBox;
  auto* autosaveRow = new QHBoxLayout;
  autosaveRow->addWidget(autosave);
  autosaveRow->addWidget(minutes);
  autosaveRow->addStretch(1);
  generalForm->addRow(autosaveRow);
  auto* extrudeStart = new QComboBox;
  extrudeStart->setObjectName(QStringLiteral("preferencesExtrudeStart"));
  generalForm->addRow(QStringLiteral("E&xtrude starts with:"), extrudeStart);

  // The form "display": a row of three settings for two pages; a row of
  // only check boxes for two pages; a note after a row; a row the table
  // does not know; a titled group of its own.
  auto* display = new QGroupBox(QStringLiteral("Display"));
  auto* displayForm = new QFormLayout(display);
  auto* background = new QComboBox;
  background->setObjectName(QStringLiteral("preferencesBackground"));
  auto* selectionColorLabel = new QLabel(QStringLiteral("Selection &color:"));
  auto* selectionColor = new QPushButton;
  selectionColor->setObjectName(QStringLiteral("selectionColor"));
  selectionColorLabel->setBuddy(selectionColor);
  auto* lineWidthLabel = new QLabel(QStringLiteral("Selected line width:"));
  auto* lineWidth = new QComboBox;
  lineWidth->setObjectName(QStringLiteral("selectedLineWidth"));
  lineWidthLabel->setBuddy(lineWidth);
  auto* backgroundRow = new QHBoxLayout;
  backgroundRow->addWidget(background);
  backgroundRow->addSpacing(12);
  backgroundRow->addWidget(selectionColorLabel);
  backgroundRow->addWidget(selectionColor);
  backgroundRow->addSpacing(12);
  backgroundRow->addWidget(lineWidthLabel);
  backgroundRow->addWidget(lineWidth);
  backgroundRow->addStretch(1);
  auto* backgroundLabel = new QLabel(QStringLiteral("Environment:"));
  backgroundLabel->setBuddy(background);
  displayForm->addRow(backgroundLabel, backgroundRow);

  auto* cube = new QCheckBox(QStringLiteral("Show the orientation cube"));
  cube->setObjectName(QStringLiteral("preferencesOrientationCube"));
  auto* compact = new QCheckBox(QStringLiteral("Compact view"));
  compact->setObjectName(QStringLiteral("preferencesCompactView"));
  auto* cubeRow = new QHBoxLayout;
  cubeRow->addWidget(cube);
  cubeRow->addSpacing(12);
  cubeRow->addWidget(compact);
  cubeRow->addStretch(1);
  if (pane) {
    displayForm->addRow(QString(), cubeRow);
  } else {
    displayForm->addRow(cubeRow);
  }

  // A row whose parts are a little apart (less than a setting's gap) stays
  // whole.
  auto* origin = new QSpinBox;
  origin->setObjectName(QStringLiteral("originSize"));
  auto* originStyle = new QComboBox;
  auto* originRow = new QHBoxLayout;
  originRow->addWidget(origin);
  originRow->addSpacing(8);
  originRow->addWidget(originStyle);
  displayForm->addRow(QStringLiteral("Origin &planes:"), originRow);

  auto* device = new QComboBox;
  device->setObjectName(QStringLiteral("renderDevice"));
  displayForm->addRow(QStringLiteral("Render device:"), device);
  auto* note = new QLabel(QStringLiteral("Takes effect when MitCad starts again."));
  displayForm->addRow(QString(), note);

  auto* unknown = new QCheckBox(QStringLiteral("A setting without a place"));
  unknown->setObjectName(QStringLiteral("noSuchSetting"));
  displayForm->addRow(unknown);

  auto* lights = new QGroupBox(QStringLiteral("Light sources"));
  lights->setObjectName(QStringLiteral("preferencesLightSources"));
  displayForm->addRow(lights);

  auto* dropDowns = new QCheckBox(QStringLiteral("Use drop-down lists for Extrude options"));
  dropDowns->setObjectName(QStringLiteral("extrudeDropDowns"));
  displayForm->addRow(dropDowns);

  // A page made whole.
  auto* cache = new QGroupBox(QStringLiteral("Cache"));
  auto* cacheForm = new QFormLayout(cache);
  auto* cacheSize = new QSpinBox;
  cacheSize->setObjectName(QStringLiteral("cacheSize"));
  cacheForm->addRow(QStringLiteral("Size:"), cacheSize);

  QHash<QString, QWidget*> forms;
  forms.insert(QStringLiteral("general"), general);
  forms.insert(QStringLiteral("display"), display);
  forms.insert(QStringLiteral("cache"), cache);
  const QHash<QString, QWidget*> bodies = composePreferencePages(forms, pane);

  // Every page composed of sections, and the whole page given; no page
  // for a page this run has no widget for.
  CHECK(bodies.contains(QStringLiteral("view3d")) && bodies.contains(QStringLiteral("appearance")));
  CHECK(bodies.contains(QStringLiteral("cache")));
  CHECK(!bodies.contains(QStringLiteral("navigation")));
  const auto on = [&bodies](const char* page) { return bodies.value(QLatin1String(page)); };

  // The forms are empty and in a page, hidden.
  CHECK(generalForm->rowCount() == 0 && displayForm->rowCount() == 0);
  CHECK(display->isHidden() && display->parentWidget() != nullptr);

  // The row of three: the background on 3D View, the colours together on
  // Appearance under the first one's label.
  CHECK(bodyOf(background, bodies) == on("view3d"));
  CHECK(bodyOf(backgroundLabel, bodies) == on("view3d"));
  CHECK(bodyOf(selectionColor, bodies) == on("appearance"));
  CHECK(bodyOf(lineWidth, bodies) == on("appearance"));
  CHECK(sectionOf(selectionColor) != nullptr && sectionOf(selectionColor) == sectionOf(lineWidth));
  CHECK(sectionOf(selectionColor) != nullptr && sectionOf(selectionColor)->title() == QStringLiteral("Colors"));
  if (QGroupBox* colors = sectionOf(selectionColor)) {
    auto* form = qobject_cast<QFormLayout*>(colors->layout());
    CHECK(form != nullptr && form->rowCount() == 1);
    CHECK(form != nullptr && form->itemAt(0, QFormLayout::LabelRole) != nullptr &&
          form->itemAt(0, QFormLayout::LabelRole)->widget() == selectionColorLabel);
  }
  CHECK(sectionOf(background) != nullptr && sectionOf(background)->title() == QStringLiteral("Environment"));
  // The check boxes: each on its page.
  CHECK(bodyOf(cube, bodies) == on("view3d"));
  CHECK(sectionOf(cube) != nullptr && sectionOf(cube)->title() == QStringLiteral("Orientation cube"));
  CHECK(bodyOf(compact, bodies) == on("appearance"));
  CHECK(sectionOf(compact) != nullptr && sectionOf(compact)->title() == QStringLiteral("Layout"));
  // Parts closer than a setting's gap: one setting.
  CHECK(bodyOf(originStyle, bodies) == on("view3d") && sectionOf(originStyle) == sectionOf(origin));
  // The note with the row before it.
  CHECK(bodyOf(note, bodies) == on("graphics") && sectionOf(note) == sectionOf(device));
  // A row the table does not know: still shown, on the form's fallback page.
  CHECK(bodyOf(unknown, bodies) == on("appearance"));
  // A titled group of its own: a section in its own right.
  CHECK(lights->parentWidget() == on("view3d"));
  CHECK(lights->title() == QStringLiteral("Light sources"));
  // A row found by its check box's text.
  CHECK(bodyOf(autosave, bodies) == on("files") && bodyOf(minutes, bodies) == on("files"));
  CHECK(bodyOf(language, bodies) == on("general"));
  // Extrude's card's page: its two settings and the note about Default
  // distance.
  CHECK(bodyOf(extrudeStart, bodies) == on("extrude") && bodyOf(dropDowns, bodies) == on("extrude"));
  CHECK(on("extrude") != nullptr && on("extrude")->findChild<QLabel*>(QStringLiteral("preferencesPageNote")) != nullptr);
  // The whole page under its header, without its own title again.
  CHECK(bodyOf(cacheSize, bodies) == on("cache"));
  CHECK(cache->title().isEmpty());
  // No frame nor inset around the whole page either: the page needs the
  // height for the lists that fill it (the dialog's and the pane's alike).
  CHECK(cache->isFlat());
  CHECK(cache->layout() != nullptr && cache->layout()->contentsMargins() == QMargins());
  // Nor the column's spacing under the header, which has no inset below.
  CHECK(on("cache") != nullptr && on("cache")->layout() != nullptr && on("cache")->layout()->spacing() == 0);
  const QWidget* header =
      on("cache") != nullptr ? on("cache")->findChild<QWidget*>(QStringLiteral("preferencesPageHeader")) : nullptr;
  CHECK(header != nullptr);
  CHECK(header != nullptr && header->layout() != nullptr && header->layout()->contentsMargins() == QMargins());
  // Tab goes down a composed page as it is drawn, not in the order the
  // forms made the widgets: the orientation cube (made after the
  // background) before the background, the origin planes after both; on
  // Appearance, Compact view (Layout) before the selection colour (Colors).
  const auto tabPlace = [](QWidget* body, QWidget* widget) {
    int place = 0;
    for (QWidget* at = body != nullptr ? body->nextInFocusChain() : nullptr; at != nullptr && at != body;
         at = at->nextInFocusChain()) {
      if (at == widget) {
        return place;
      }
      ++place;
    }
    return -1;
  };
  CHECK(tabPlace(on("view3d"), cube) >= 0 && tabPlace(on("view3d"), cube) < tabPlace(on("view3d"), background));
  CHECK(tabPlace(on("view3d"), background) < tabPlace(on("view3d"), origin));
  CHECK(tabPlace(on("appearance"), compact) >= 0 &&
        tabPlace(on("appearance"), compact) < tabPlace(on("appearance"), selectionColor));
  // Each page's header: its name and its line, side by side.
  for (auto it = bodies.constBegin(); it != bodies.constEnd(); ++it) {
    const PreferencePage* page = findPreferencePage(it.key());
    CHECK(page != nullptr);
    const auto* title = it.value()->findChild<QLabel*>(QStringLiteral("preferencesPageTitle"));
    const auto* line = it.value()->findChild<QLabel*>(QStringLiteral("preferencesPageDescription"));
    CHECK(title != nullptr && page != nullptr && title->text() == QLatin1String(page->name));
    CHECK(line != nullptr && !line->text().isEmpty());
  }
  // Sections are not settings for the search.
  for (QGroupBox* box : on("appearance")->findChildren<QGroupBox*>()) {
    CHECK(box->property("preferencesSection").toBool());
  }
  qDeleteAll(bodies);
}

void listTests() {
  QListWidget list;
  addPreferencesHeading(&list, QStringLiteral("Look"));
  addPreferencesPageRow(&list, QStringLiteral("Appearance"), QIcon(), 0);
  addPreferencesPageRow(&list, QStringLiteral("3D View"), QIcon(), 1);
  addPreferencesHeading(&list, QStringLiteral("Work"));
  addPreferencesPageRow(&list, QStringLiteral("General"), QIcon(), 2);
  CHECK(preferencesRowIsHeading(&list, 0) && preferencesRowIsHeading(&list, 3));
  CHECK(!preferencesRowIsHeading(&list, 1));
  CHECK(preferencesPageOfRow(&list, 0) == -1 && preferencesPageOfRow(&list, 3) == -1);
  CHECK(preferencesPageOfRow(&list, 4) == 2);
  CHECK(preferencesRowOfPage(&list, 2) == 4 && preferencesRowOfPage(&list, 0) == 1);
  CHECK(preferencesRowOfPage(&list, 7) == -1);
  // A heading cannot be chosen.
  CHECK(!(list.item(0)->flags() & Qt::ItemIsSelectable));
  list.setCurrentRow(4);
  CHECK(preferencesCurrentPage(&list) == 2);
  // Home goes to the first page's row, not to the heading above it; End to
  // the last page's row.
  QKeyEvent home(QEvent::KeyPress, Qt::Key_Home, Qt::NoModifier);
  QCoreApplication::sendEvent(&list, &home);
  CHECK(list.currentRow() == 1 && preferencesCurrentPage(&list) == 0);
  QKeyEvent end(QEvent::KeyPress, Qt::Key_End, Qt::NoModifier);
  QCoreApplication::sendEvent(&list, &end);
  CHECK(list.currentRow() == 4);
  // A list of one row per page: the row is the page.
  QListWidget plain;
  plain.addItems({QStringLiteral("General"), QStringLiteral("Sketch")});
  CHECK(preferencesPageOfRow(&plain, 1) == 1 && preferencesRowOfPage(&plain, 1) == 1);
}

// The string literals of `source` that name the General page, comment lines
// left out and a literal split over lines read as one.
QStringList generalPageTexts(const QString& source) {
  static const QRegularExpression comment(QStringLiteral("^[ \\t]*//.*$"), QRegularExpression::MultilineOption);
  static const QRegularExpression split(QStringLiteral("\"\\s*\\n\\s*\""));
  static const QRegularExpression named(
      QStringLiteral("\"[^\"\\n]*(?:General page|(?:Preferences|Settings) [›>] General)[^\"\\n]*\""));
  QString code = source;
  code.remove(comment);
  code.remove(split);
  QStringList texts;
  for (QRegularExpressionMatchIterator it = named.globalMatch(code); it.hasNext();) {
    texts << it.next().captured(0);
  }
  return texts;
}

// The settings mitcad#5812 moved off the General page are named on their
// pages (mitcad#6454): a text that names the General page is about one of
// its own settings, by the setting's control and its name in the text.
void generalPageTextTests() {
  // The scan itself: a whole and a split text found, a comment not.
  CHECK(generalPageTexts(QStringLiteral("  tr(\"X on the General page of Tools\");\n")).size() == 1);
  CHECK(generalPageTexts(QStringLiteral("  tr(\"X on the General \"\n     \"page of Tools\");\n")).size() == 1);
  CHECK(generalPageTexts(QStringLiteral("  // \"X on the General page\"\n")).isEmpty());

  struct GeneralSetting {
    const char* control;
    const char* name;
  };
  static constexpr GeneralSetting kNamed[] = {{"preferencesLanguage", "Language"}};
  for (const GeneralSetting& setting : kNamed) {
    CHECK(preferencePageOfRow(QLatin1String(setting.control)) == QStringLiteral("general"));
  }
  const QString root = QString::fromUtf8(MITCAD_TEST_PREFERENCE_TEXT_SOURCES);
  int found = 0;
  QDirIterator files(root, {QStringLiteral("*.cpp"), QStringLiteral("*.hpp"), QStringLiteral("*.mm")}, QDir::Files,
                     QDirIterator::Subdirectories);
  while (files.hasNext()) {
    const QString path = files.next();
    if (path.startsWith(root + QStringLiteral("/tests/"))) {
      continue;
    }
    QFile file(path);
    const bool opened = file.open(QIODevice::ReadOnly | QIODevice::Text);
    CHECK(opened);
    if (!opened) {
      continue;
    }
    const QByteArray bytes = file.readAll();
    if (!bytes.contains("General")) {
      continue;
    }
    for (const QString& text : generalPageTexts(QString::fromUtf8(bytes))) {
      ++found;
      bool own = false;
      for (const GeneralSetting& setting : kNamed) {
        own = own || text.contains(QLatin1String(setting.name));
      }
      if (!own) {
        std::fprintf(stderr, "%s: %s\n", qPrintable(path), qPrintable(text));
      }
      CHECK(own);
    }
  }
  // The --language option's help names it: the sources were read.
  CHECK(found > 0);
}

} // namespace

int preferencePagesTests() {
  failures = 0;
  tableTests();
  composeTests(false);
  composeTests(true);
  listTests();
  generalPageTextTests();
  return failures;
}
MITCAD_UNIT_TEST(preferencePagesTests);
