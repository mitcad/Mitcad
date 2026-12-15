// SPDX-License-Identifier: MIT
// A field's preference link (mitcad#3246, GitHub mitcad/Mitcad#857): the
// mapping from fields to settings names each setting by its page's id and
// its control's object name; the inputs that have a preference behind them
// get theirs (Default distance, Extrude's Operation, a link of its own) and
// an edit or another input none; the button names the setting and says when
// it applies in its tooltip and accessible name, and a click, Return or
// Space opens it in the window the button is in; Preferences shows the
// setting on its page: its sub-tab opened, its label and control painted as
// a search match, the keyboard given, and the search's earlier looks put
// back.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/PreferenceLinks.hpp"
#include "framework/PreferencesSearch.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <initializer_list>
#include <set>
#include <string>

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QFormLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QListWidget>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "preference_links.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void flush() {
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::sendPostedEvents();
    QCoreApplication::processEvents();
  }
}

void tableTests() {
  // Each link once, on a page Preferences has, at a named control.
  std::set<std::string> ids;
  for (const PreferenceLink& link : PreferenceLinks::all()) {
    CHECK(ids.insert(link.id).second);
    const QString page = QLatin1String(link.page);
    CHECK(page == QLatin1String("general") || page == QLatin1String("sketch"));
    CHECK(QLatin1String(link.control).size() > 0);
    CHECK(PreferenceLinks::find(QLatin1String(link.id)) == &link);
  }
  CHECK(PreferenceLinks::find(QStringLiteral("no_such_setting")) == nullptr);

  const PreferenceLink* profiles = PreferenceLinks::find(QLatin1String(kShowProfilesLink));
  const PreferenceLink* extrude = PreferenceLinks::find(QLatin1String(kExtrudeStartLink));
  const PreferenceLink* distance = PreferenceLinks::find(QLatin1String(kDefaultDistanceLink));
  CHECK(profiles != nullptr && extrude != nullptr && distance != nullptr);
  if (profiles == nullptr || extrude == nullptr || distance == nullptr) {
    return;
  }
  // The targets the reported case and the second case name.
  CHECK(QLatin1String(profiles->page) == QLatin1String("sketch"));
  CHECK(QLatin1String(profiles->control) == QLatin1String("showProfilesOnOpen"));
  CHECK(QLatin1String(extrude->page) == QLatin1String("general"));
  CHECK(QLatin1String(extrude->control) == QLatin1String("preferencesExtrudeStart"));
  CHECK(QLatin1String(distance->control) == QLatin1String("preferencesDefaultDistance"));

  // The setting's label as Preferences shows it: no mnemonic, no colon.
  CHECK(PreferenceLinks::settingName(*extrude) == QStringLiteral("Extrude starts with"));
  CHECK(PreferenceLinks::settingName(*distance) == QStringLiteral("Default distance"));
  CHECK(PreferenceLinks::settingName(*profiles) == QStringLiteral("Show profiles when a sketch opens"));
#ifdef Q_OS_MACOS
  const QString window = QStringLiteral("Settings");
#else
  const QString window = QStringLiteral("Preferences");
#endif
  CHECK(PreferenceLinks::settingPath(*extrude) == window + QStringLiteral(" › General › Extrude starts with"));
  CHECK(PreferenceLinks::settingPath(*profiles) ==
        window + QStringLiteral(" › Sketch › Show profiles when a sketch opens"));
  // It says that the setting gives the starting value, and when.
  CHECK(PreferenceLinks::accessibleName(*profiles) ==
        QStringLiteral("Starting value: ") + PreferenceLinks::settingPath(*profiles));
  const QString tip = PreferenceLinks::tooltip(*profiles);
  CHECK(tip.startsWith(PreferenceLinks::accessibleName(*profiles)));
  CHECK(tip.contains(QStringLiteral("the open sketch only")));
  CHECK(!tip.contains(QLatin1Char('&')));
  CHECK(PreferenceLinks::tooltip(*extrude).contains(QStringLiteral("an edit keeps its own")));
  CHECK(PreferenceLinks::accessibleDescription(*extrude).endsWith(QStringLiteral("Opens the setting.")));

  // Project's Project the Face's Edges into a Sketch on a Face (mitcad#4700):
  // Preferences › Sketch's box, by its label there, and when it applies.
  const PreferenceLink* face = PreferenceLinks::find(QLatin1String(kProjectFaceLink));
  CHECK(face != nullptr);
  if (face == nullptr) {
    return;
  }
  CHECK(QLatin1String(face->page) == QLatin1String("sketch"));
  CHECK(QLatin1String(face->control) == QLatin1String("projectFaceOnCreate"));
  CHECK(PreferenceLinks::settingName(*face) == QStringLiteral("Project the face's edges into a sketch on a face"));
  CHECK(PreferenceLinks::settingPath(*face) ==
        window + QStringLiteral(" › Sketch › Project the face's edges into a sketch on a face"));
  CHECK(PreferenceLinks::tooltip(*face).contains(QStringLiteral("The next sketch on a planar face")));
  CHECK(!PreferenceLinks::tooltip(*face).contains(QLatin1Char('&')));
}

void inputTests() {
  CommandDef extrude;
  extrude.autoOperation = true;
  CommandDef revolve; // an Operation without the automatic choice
  const InputDef operation = choiceInput(QStringLiteral("operation"), QStringLiteral("Operation"),
                                         {{QStringLiteral("new_body"), QStringLiteral("New Body")}},
                                         QStringLiteral("new_body"));
  const InputDef distance =
      valueInput(QStringLiteral("distance"), QStringLiteral("Distance"), ValueKind::Length, QStringLiteral("10 mm"))
          .withDefaultDistance();
  const InputDef angle =
      valueInput(QStringLiteral("angle"), QStringLiteral("Angle"), ValueKind::Angle, QStringLiteral("90 deg"));
  const InputDef own = checkInput(QStringLiteral("shown"), QStringLiteral("Shown"))
                           .withPreferenceLink(QLatin1String(kShowProfilesLink));

  CHECK(preferenceLinkOf(extrude, operation, false) == QLatin1String(kExtrudeStartLink));
  CHECK(preferenceLinkOf(extrude, distance, false) == QLatin1String(kDefaultDistanceLink));
  CHECK(preferenceLinkOf(revolve, distance, false) == QLatin1String(kDefaultDistanceLink));
  CHECK(preferenceLinkOf(revolve, own, false) == QLatin1String(kShowProfilesLink));
  // No preference behind it: no link.
  CHECK(preferenceLinkOf(revolve, operation, false).isEmpty());
  CHECK(preferenceLinkOf(extrude, angle, false).isEmpty());
  // An edit keeps its own values.
  CHECK(preferenceLinkOf(extrude, operation, true).isEmpty());
  CHECK(preferenceLinkOf(extrude, distance, true).isEmpty());
}

struct Opened {
  QString page;
  QString control;
  int count = 0;
};

void buttonTests() {
  CHECK(PreferenceLinkButton::create(QStringLiteral("no_such_setting")) == nullptr);

  // Two design windows, each with its own opener.
  QWidget first;
  QWidget second;
  QObject firstOwner;
  QObject secondOwner;
  Opened inFirst;
  Opened inSecond;
  PreferenceLinks::setOpener(&first, &firstOwner, [&inFirst](const QString& page, const QString& control) {
    inFirst.page = page;
    inFirst.control = control;
    ++inFirst.count;
  });
  PreferenceLinks::setOpener(&second, &secondOwner, [&inSecond](const QString& page, const QString& control) {
    inSecond.page = page;
    inSecond.control = control;
    ++inSecond.count;
  });

  auto* panel = new QWidget(&first);
  auto* layout = new QVBoxLayout(panel);
  PreferenceLinkButton* profiles = PreferenceLinkButton::create(QLatin1String(kShowProfilesLink));
  CHECK(profiles != nullptr);
  if (profiles == nullptr) {
    return;
  }
  layout->addWidget(profiles);
  const PreferenceLink* link = PreferenceLinks::find(QLatin1String(kShowProfilesLink));
  CHECK(profiles->linkId() == QLatin1String(kShowProfilesLink));
  CHECK(link != nullptr && profiles->accessibleName() == PreferenceLinks::accessibleName(*link));
  CHECK(link != nullptr && profiles->toolTip() == PreferenceLinks::tooltip(*link));
  CHECK(!profiles->accessibleDescription().isEmpty());
  CHECK(!profiles->icon().isNull());
  // Tab reaches it; a click leaves the keyboard where it was.
  CHECK(profiles->focusPolicy() == Qt::TabFocus);

  // A click opens the setting in its own window, once the click returned.
  profiles->click();
  CHECK(inFirst.count == 0);
  flush();
  CHECK(inFirst.count == 1 && inSecond.count == 0);
  CHECK(inFirst.page == QStringLiteral("sketch") && inFirst.control == QStringLiteral("showProfilesOnOpen"));

  // Return, Enter and Space open it too.
  for (const int key : {int(Qt::Key_Return), int(Qt::Key_Enter), int(Qt::Key_Space)}) {
    const int before = inFirst.count;
    QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier, key == Qt::Key_Space ? QStringLiteral(" ") : QString());
    QCoreApplication::sendEvent(profiles, &press);
    QKeyEvent release(QEvent::KeyRelease, key, Qt::NoModifier, key == Qt::Key_Space ? QStringLiteral(" ") : QString());
    QCoreApplication::sendEvent(profiles, &release);
    flush();
    CHECK(inFirst.count == before + 1);
  }
  // Return is the button's, not a window's shortcut.
  QKeyEvent shortcut(QEvent::ShortcutOverride, Qt::Key_Return, Qt::NoModifier);
  shortcut.ignore();
  QCoreApplication::sendEvent(profiles, &shortcut);
  CHECK(shortcut.isAccepted());

  // A button in the other window opens it there.
  auto* other = new QWidget(&second);
  PreferenceLinkButton* extrude = PreferenceLinkButton::create(QLatin1String(kExtrudeStartLink), other);
  CHECK(extrude != nullptr);
  if (extrude != nullptr) {
    extrude->click();
    flush();
    CHECK(inSecond.count == 1 && inSecond.page == QStringLiteral("general") &&
          inSecond.control == QStringLiteral("preferencesExtrudeStart"));
  }
  CHECK(!PreferenceLinks::open(QStringLiteral("no_such_setting"), profiles));
}

// A page as Preferences builds them: a form with a label row and a check
// box, and a sub-tab with the setting on its second tab.
void showTests() {
  QWidget general;
  auto* form = new QFormLayout(&general);
  auto* units = new QComboBox;
  units->setObjectName(QStringLiteral("newDesignUnits"));
  form->addRow(QStringLiteral("Default &units for new designs:"), units);
  auto* start = new QComboBox;
  start->setObjectName(QStringLiteral("preferencesExtrudeStart"));
  start->addItems({QStringLiteral("Operation from the bodies it touches"), QStringLiteral("New Body")});
  form->addRow(QStringLiteral("E&xtrude starts with:"), start);
  auto* startLabel = qobject_cast<QLabel*>(form->labelForField(start));

  QWidget sketch;
  auto* layout = new QVBoxLayout(&sketch);
  auto* tabs = new QTabWidget;
  layout->addWidget(tabs);
  auto* first = new QWidget;
  auto* firstLayout = new QVBoxLayout(first);
  firstLayout->addWidget(new QCheckBox(QStringLiteral("Click adds to the selection in sketches")));
  tabs->addTab(first, QStringLiteral("Editing"));
  auto* second = new QWidget;
  auto* secondLayout = new QVBoxLayout(second);
  auto* profiles = new QCheckBox(QStringLiteral("Show &profiles when a sketch opens"));
  profiles->setObjectName(QStringLiteral("showProfilesOnOpen"));
  secondLayout->addWidget(profiles);
  tabs->addTab(second, QStringLiteral("Opening"));

  // The free reveal: the sub-tab opened, nothing painted.
  CHECK(tabs->currentIndex() == 0);
  CHECK(revealPreferenceControl(&sketch, QStringLiteral("showProfilesOnOpen")) == profiles);
  CHECK(tabs->currentIndex() == 1);
  CHECK(revealPreferenceControl(&sketch, QStringLiteral("noSuchControl")) == nullptr);
  CHECK(preferenceFocusTarget(start) == start);

  QListWidget list;
  list.addItems({QStringLiteral("General"), QStringLiteral("Sketch")});
  list.setCurrentRow(0);
  PreferencesSearchField field(&list, [&list](int row) { list.setCurrentRow(row); });
  field.addPage(&general, QStringLiteral("General"), {});
  field.addPage(&sketch, QStringLiteral("Sketch"), {});
  const QColor match = themeColor(ColorRole::SearchMatch);
  const auto painted = [&match](const QWidget* widget) {
    return widget->palette().color(QPalette::Active, QPalette::WindowText) == match;
  };

  // A search's matches are put back; the setting's page shown, its sub-tab
  // opened, the setting painted.
  field.setText(QStringLiteral("units"));
  tabs->setCurrentIndex(0);
  CHECK(field.showSetting(1, QStringLiteral("showProfilesOnOpen")) == profiles);
  CHECK(field.text().isEmpty());
  CHECK(list.currentRow() == 1);
  CHECK(tabs->currentIndex() == 1);
  CHECK(painted(profiles));
  CHECK(profiles->property(PreferencesSearch::kMatchProperty).toBool());

  // A form row: its label painted too; the earlier setting put back.
  CHECK(field.showSetting(0, QStringLiteral("preferencesExtrudeStart")) == start);
  CHECK(list.currentRow() == 0);
  CHECK(startLabel != nullptr && painted(startLabel));
  CHECK(painted(start));
  CHECK(!painted(profiles));
  CHECK(!profiles->testAttribute(Qt::WA_SetPalette));
  // A search afterwards puts the setting's looks back.
  field.setText(QStringLiteral("xyzzy"));
  CHECK(!painted(start));
  CHECK(!painted(startLabel));
  // A control the page does not have: nothing shown.
  CHECK(field.showSetting(0, QStringLiteral("showProfilesOnOpen")) == nullptr);
  CHECK(field.showSetting(5, QStringLiteral("preferencesExtrudeStart")) == nullptr);
}

} // namespace

int preferenceLinksTests() {
  failures = 0;
  tableTests();
  inputTests();
  buttonTests();
  showTests();
  return failures;
}
MITCAD_UNIT_TEST(preferenceLinksTests);
