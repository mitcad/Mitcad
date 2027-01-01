// SPDX-License-Identifier: MIT
// A field's preference link (mitcad#3246, GitHub mitcad/Mitcad#857): the
// mapping from fields to settings names each setting by its page's id and
// its control's object name; a command card's settings button (mitcad#5827)
// opens the settings behind its inputs (Extrude's for its automatic
// Operation, Default distance, a link of its own), new and edited alike,
// and a card without such inputs has none; the button names the setting
// and says when it applies in its tooltip and accessible name, and a
// click, Return, Enter or Space opens it in the window the button is in,
// never the window's own Return or Enter; Tab gives it the keyboard, a
// click and a window that becomes active do not, and its focus ring shows
// in the light and the dark theme (mitcad#6317); a card in a window of its
// own takes the keyboard from the design's window for it (mitcad#6453); a
// field that is hidden or disabled does not leave its keyboard to it, nor to a
// choice's tile, also while a popup is open over the card or another window is
// the active one (mitcad#7863), so that Return stays the card's OK, while Tab
// from a widget that hides once it lost the keyboard reaches it
// (mitcad#7660); Preferences shows the setting on
// its page: its sub-tab opened, its label and control painted as a search
// match, the keyboard given, and the search's earlier looks put back.
#include "UnitTests.hpp"
#include "framework/ChoiceTileButton.hpp"
#include "framework/Command.hpp"
#include "framework/GlassCard.hpp"
#include "framework/PreferenceLinks.hpp"
#include "framework/PreferencesSearch.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <set>
#include <string>
#include <utility>

#include <QApplication>
#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QFocusEvent>
#include <QFormLayout>
#include <QGuiApplication>
#include <QImage>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QObject>
#include <QPalette>
#include <QPixmap>
#include <QPoint>
#include <QTabWidget>
#include <QToolButton>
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

// The user's Tab in `from`.
void pressTab(QWidget* from) {
  QKeyEvent press(QEvent::KeyPress, Qt::Key_Tab, Qt::NoModifier, QStringLiteral("\t"));
  QCoreApplication::sendEvent(from, &press);
  flush();
}

void tableTests() {
  // Each link once, on a page Preferences has, at a named control.
  std::set<std::string> ids;
  for (const PreferenceLink& link : PreferenceLinks::all()) {
    CHECK(ids.insert(link.id).second);
    const QString page = QLatin1String(link.page);
    // The pages since mitcad#5812: the Extrude card's and the Selection
    // card's own, Design and Sketch.
    CHECK(page == QLatin1String("extrude") || page == QLatin1String("selection_card") ||
          page == QLatin1String("design") || page == QLatin1String("sketch"));
    CHECK(QLatin1String(link.control).size() > 0);
    CHECK(PreferenceLinks::find(QLatin1String(link.id)) == &link);
    // Its line of the button's tooltip is a short one (docs/development.md,
    // code conventions; mitcad#7182).
    CHECK(QString::fromUtf8(link.when).size() <= 100);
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
  CHECK(QLatin1String(extrude->page) == QLatin1String("extrude"));
  CHECK(QLatin1String(extrude->control) == QLatin1String("preferencesExtrudeStart"));
  CHECK(QLatin1String(distance->page) == QLatin1String("design"));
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
  CHECK(PreferenceLinks::settingPath(*extrude) == window + QStringLiteral(" › Extrude › Extrude starts with"));
  CHECK(PreferenceLinks::settingPath(*distance) == window + QStringLiteral(" › Design › Default distance"));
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
  // A card's settings button (mitcad#5827): the settings behind the card,
  // derived from its command's inputs, the same for a new feature and an
  // edit (settingsLinkOf takes no editing flag).
  const InputDef operation = choiceInput(QStringLiteral("operation"), QStringLiteral("Operation"),
                                         {{QStringLiteral("new_body"), QStringLiteral("New Body")}},
                                         QStringLiteral("new_body"));
  const InputDef distance =
      valueInput(QStringLiteral("distance"), QStringLiteral("Distance"), ValueKind::Length, QStringLiteral("10 mm"))
          .withDefaultDistance();
  const InputDef angle =
      valueInput(QStringLiteral("angle"), QStringLiteral("Angle"), ValueKind::Angle, QStringLiteral("90 deg"));
  const InputDef face = checkInput(QStringLiteral("project_face"), QStringLiteral("Project Face"))
                            .withPreferenceLink(QLatin1String(kProjectFaceLink));
  const InputDef own = checkInput(QStringLiteral("shown"), QStringLiteral("Shown"))
                           .withPreferenceLink(QLatin1String(kShowProfilesLink));

  // Extrude: the automatic Operation names the card's settings ahead of
  // its Default distance.
  CommandDef extrude;
  extrude.autoOperation = true;
  extrude.inputs = {operation, distance, angle};
  CHECK(settingsLinkOf(extrude) == QLatin1String(kExtrudeSettingsLink));
  // Chamfer, Offset Face and the rest: Default distance, also in a list's
  // rows (Chamfer's sets).
  CommandDef chamfer;
  const InputDef sets = listInput(QStringLiteral("sets"), QStringLiteral("Sets"), {distance}, QString(), QString());
  chamfer.inputs = {angle, sets};
  CHECK(settingsLinkOf(chamfer) == QLatin1String(kDistanceSettingsLink));
  CommandDef offsetFace;
  offsetFace.inputs = {operation, distance};
  CHECK(settingsLinkOf(offsetFace) == QLatin1String(kDistanceSettingsLink));
  // Project: its box's own link, by its card-level row.
  CommandDef project;
  project.inputs = {angle, face};
  CHECK(settingsLinkOf(project) == QLatin1String(kProjectSettingsLink));
  // While the card does not show the box's row (Project on a drawing
  // sketch, mitcad#6815): no settings.
  const CommandState opened;
  bool boxShown = false;
  InputDef faceInDesign = face;
  faceInDesign.visible = [&boxShown](const CommandState&) { return boxShown; };
  CommandDef projectOnSheet;
  projectOnSheet.inputs = {angle, faceInDesign};
  CHECK(settingsLinkOf(project, &opened) == QLatin1String(kProjectSettingsLink));
  CHECK(settingsLinkOf(projectOnSheet, &opened).isEmpty());
  boxShown = true;
  CHECK(settingsLinkOf(projectOnSheet, &opened) == QLatin1String(kProjectSettingsLink));
  // A Default distance keeps its button while its row is not shown: another
  // choice in the card shows it.
  InputDef laterDistance = distance;
  laterDistance.visible = [](const CommandState&) { return false; };
  CommandDef later;
  later.inputs = {laterDistance};
  CHECK(settingsLinkOf(later, &opened) == QLatin1String(kDistanceSettingsLink));
  // A link with no card-level row of its own: itself.
  CommandDef other;
  other.inputs = {own};
  CHECK(settingsLinkOf(other) == QLatin1String(kShowProfilesLink));
  CHECK(cardLinkOf(QLatin1String(kExtrudeStartLink)) == QLatin1String(kExtrudeSettingsLink));
  CHECK(cardLinkOf(QLatin1String(kDefaultDistanceLink)) == QLatin1String(kDistanceSettingsLink));
  CHECK(cardLinkOf(QLatin1String(kProjectFaceLink)) == QLatin1String(kProjectSettingsLink));
  CHECK(cardLinkOf(QLatin1String(kShowProfilesLink)) == QLatin1String(kShowProfilesLink));
  // An Operation without the automatic choice, an angle: no settings.
  CommandDef revolve;
  revolve.inputs = {operation, angle};
  CHECK(settingsLinkOf(revolve).isEmpty());
  // Choices shown as icon buttons (Joint's Type, mitcad#7660), also in a row
  // not shown yet: the drop-down lists' setting, after the others.
  InputDef kind = choiceInput(QStringLiteral("kind"), QStringLiteral("Type"),
                              {{QStringLiteral("rigid"), QStringLiteral("Rigid")}}, QStringLiteral("rigid"))
                      .withChoiceIcons({{QStringLiteral("rigid"), QStringLiteral("joint-rigid")}});
  kind.visible = [](const CommandState&) { return false; };
  CommandDef joint;
  joint.inputs = {angle, kind};
  CHECK(settingsLinkOf(joint, &opened) == QLatin1String(kChoiceListsSettingsLink));
  joint.inputs = {kind, distance};
  CHECK(settingsLinkOf(joint, &opened) == QLatin1String(kDistanceSettingsLink));
  // A link the command names itself wins.
  revolve.settingsLink = QLatin1String(kExtrudeSettingsLink);
  CHECK(settingsLinkOf(revolve) == QLatin1String(kExtrudeSettingsLink));

  // The card-level rows: on the setting's page today, at its control,
  // named "Settings: …" with a sentence that fits an edit too.
  for (const char* id :
       {kExtrudeSettingsLink, kDistanceSettingsLink, kProjectSettingsLink, kChoiceListsSettingsLink,
        kSelectionCardSettingsLink}) {
    const PreferenceLink* link = PreferenceLinks::find(QLatin1String(id));
    CHECK(link != nullptr);
    if (link == nullptr) {
      continue;
    }
    CHECK(link->applies == PreferenceApplies::Card);
    CHECK(PreferenceLinks::accessibleName(*link) == QStringLiteral("Settings: ") + PreferenceLinks::settingPath(*link));
    CHECK(PreferenceLinks::tooltip(*link).startsWith(PreferenceLinks::accessibleName(*link)));
    CHECK(!PreferenceLinks::tooltip(*link).contains(QStringLiteral("an edit keeps")));
    CHECK(!PreferenceLinks::tooltip(*link).contains(QLatin1Char('&')));
  }
  // Each card row is on its field row's page, at its control, with its
  // label: it follows the field row wherever Preferences holds the setting
  // (mitcad#5812's pages, mitcad#6009).
  for (const auto& [field, card] : {std::make_pair(kExtrudeStartLink, kExtrudeSettingsLink),
                                    std::make_pair(kDefaultDistanceLink, kDistanceSettingsLink),
                                    std::make_pair(kProjectFaceLink, kProjectSettingsLink),
                                    std::make_pair(kChoiceListsLink, kChoiceListsSettingsLink)}) {
    const PreferenceLink* fieldRow = PreferenceLinks::find(QLatin1String(field));
    const PreferenceLink* cardRow = PreferenceLinks::find(QLatin1String(card));
    CHECK(fieldRow != nullptr && cardRow != nullptr);
    if (fieldRow == nullptr || cardRow == nullptr) {
      continue;
    }
    CHECK(QLatin1String(cardRow->page) == QLatin1String(fieldRow->page));
    CHECK(QLatin1String(cardRow->pageName) == QLatin1String(fieldRow->pageName));
    CHECK(QLatin1String(cardRow->control) == QLatin1String(fieldRow->control));
    CHECK(QLatin1String(cardRow->label) == QLatin1String(fieldRow->label));
    CHECK(QLatin1String(cardRow->when) != QLatin1String(fieldRow->when));
  }

  // The Selection card's (mitcad#6009): no command's inputs name it; its
  // own page under Work, at the button whose menu checks the lines, named
  // by that button's text there.
  const PreferenceLink* selectionCard = PreferenceLinks::find(QLatin1String(kSelectionCardSettingsLink));
  CHECK(selectionCard != nullptr);
  if (selectionCard == nullptr) {
    return;
  }
  CHECK(QLatin1String(selectionCard->page) == QLatin1String("selection_card"));
  CHECK(QLatin1String(selectionCard->control) == QLatin1String("selectionCardFields"));
#ifdef Q_OS_MACOS
  const QString window = QStringLiteral("Settings");
#else
  const QString window = QStringLiteral("Preferences");
#endif
  CHECK(PreferenceLinks::settingPath(*selectionCard) == window + QStringLiteral(" › Selection card › Lines"));
  CHECK(PreferenceLinks::accessibleName(*selectionCard) ==
        QStringLiteral("Settings: ") + window + QStringLiteral(" › Selection card › Lines"));
  CHECK(PreferenceLinks::tooltip(*selectionCard).contains(QStringLiteral("Which lines the card shows")));
  for (const CommandDef* def : {&extrude, &chamfer, &offsetFace, &project, &other, &revolve}) {
    CHECK(settingsLinkOf(*def) != QLatin1String(kSelectionCardSettingsLink));
  }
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
  // Held down, Return opens it once.
  {
    const int before = inFirst.count;
    QKeyEvent again(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier, QString(), true);
    QCoreApplication::sendEvent(profiles, &again);
    flush();
    CHECK(inFirst.count == before);
  }
  // Return, the keypad's Enter and Space are the button's, not a window's
  // shortcut (the card's OK).
  for (const int key : {int(Qt::Key_Return), int(Qt::Key_Enter), int(Qt::Key_Space)}) {
    QKeyEvent shortcut(QEvent::ShortcutOverride, key,
                       key == Qt::Key_Enter ? Qt::KeyboardModifiers(Qt::KeypadModifier) : Qt::NoModifier);
    shortcut.ignore();
    QCoreApplication::sendEvent(profiles, &shortcut);
    CHECK(shortcut.isAccepted());
  }

  // A button in the other window opens it there.
  auto* other = new QWidget(&second);
  PreferenceLinkButton* extrude = PreferenceLinkButton::create(QLatin1String(kExtrudeStartLink), other);
  CHECK(extrude != nullptr);
  if (extrude != nullptr) {
    extrude->click();
    flush();
    CHECK(inSecond.count == 1 && inSecond.page == QStringLiteral("extrude") &&
          inSecond.control == QStringLiteral("preferencesExtrudeStart"));
  }
  CHECK(!PreferenceLinks::open(QStringLiteral("no_such_setting"), profiles));
}

// How far two colors are apart in their channels, at most.
int apart(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

// The keyboard on a card's settings button (mitcad#6317).
void focusTests() {
  // A window whose only widget that Tab reaches is the button, as a card in
  // a window of its own without a value field: it becomes active and the
  // button does not take the keyboard.
  QWidget card;
  auto* layout = new QVBoxLayout(&card);
  PreferenceLinkButton* button = PreferenceLinkButton::create(QLatin1String(kExtrudeSettingsLink), &card);
  CHECK(button != nullptr);
  if (button == nullptr) {
    return;
  }
  layout->addWidget(button);
  card.show();
  card.activateWindow();
  flush();
  CHECK(QApplication::activeWindow() == &card);
  CHECK(card.focusWidget() == nullptr);
  CHECK(!button->hasFocus());

  // Tab gives it the keyboard; another window (Preferences) takes it and
  // the card gives it back to the button.
  pressTab(&card);
  CHECK(button->hasFocus());
  {
    QWidget preferences;
    auto* rows = new QVBoxLayout(&preferences);
    auto* setting = new QLineEdit;
    rows->addWidget(setting);
    preferences.show();
    preferences.activateWindow();
    setting->setFocus(Qt::OtherFocusReason);
    flush();
    CHECK(QApplication::activeWindow() == &preferences);
    CHECK(!button->hasFocus());
    preferences.hide();
    card.activateWindow();
    flush();
  }
  CHECK(QApplication::activeWindow() == &card);
  CHECK(button->hasFocus());

  // Its ring in the accent at every edge, and none without the keyboard, in
  // the light and the dark theme: the plain button of a command card's title
  // row, then the flat one of the Selection card, whose style sheet leaves
  // its own palette without a background colour (mitcad#6453: the dark
  // theme's accent on a light card).
  auto* field = new QLineEdit;
  layout->addWidget(field);
  flush();
  for (const auto& [flat, dark] : {std::pair(false, false), std::pair(false, true), std::pair(true, false),
                                   std::pair(true, true)}) {
    if (flat) {
      setFlatCardButton(button);
    }
    const QPalette palette = themePalette(dark);
    card.setPalette(palette);
    const QColor accent = accentColor(palette);
    CHECK(isDarkPalette(surfacePalette(button)) == dark);
    CHECK(contrastRatio(accent, palette.color(QPalette::Window)) >= 3.0);
    for (const bool focused : {true, false}) {
      if (focused) {
        button->giveKeyboard(Qt::TabFocusReason);
      } else {
        field->setFocus(Qt::OtherFocusReason);
      }
      flush();
      CHECK(button->hasFocus() == focused);
      const QImage shot = card.grab(button->geometry()).toImage();
      CHECK(shot.width() > 8 && shot.height() > 8);
      if (shot.width() <= 8 || shot.height() <= 8) {
        continue;
      }
      const QPoint middle = shot.rect().center();
      for (const QPoint& edge : {QPoint(middle.x(), 0), QPoint(middle.x(), shot.height() - 1), QPoint(0, middle.y()),
                                 QPoint(shot.width() - 1, middle.y())}) {
        CHECK((apart(shot.pixelColor(edge), accent) <= 24) == focused);
      }
    }
  }
}

// The keyboard given to the button from the design's window, whose card is a
// window of its own (mitcad#6453: the Selection card, reached by Tab from
// the 3D view): the card's window becomes the active one after the button
// asked for the keyboard, and the button keeps it.
void otherWindowTests() {
  QWidget design;
  auto* rows = new QVBoxLayout(&design);
  auto* view = new QLineEdit;
  rows->addWidget(view);
  auto* card = new GlassCard(&design);
  PreferenceLinkButton* button = PreferenceLinkButton::create(QLatin1String(kSelectionCardSettingsLink));
  CHECK(button != nullptr);
  if (button == nullptr) {
    return;
  }
  card->setContent(button);
  card->setWindowed(true);
  design.show();
  design.activateWindow();
  view->setFocus(Qt::OtherFocusReason);
  card->show();
  flush();
  // The card that shows takes no keyboard.
  design.activateWindow();
  flush();
  CHECK(button->isVisible() && button->window() == card);
  CHECK(QApplication::activeWindow() == &design);
  CHECK(view->hasFocus() && !button->hasFocus());

  button->giveKeyboard(Qt::TabFocusReason);
  flush();
  CHECK(QApplication::activeWindow() == card);
  CHECK(button->hasFocus());

  // Back in the design's window the view has it again.
  design.activateWindow();
  flush();
  CHECK(view->hasFocus() && !button->hasFocus());
}

// A window whose only stop of Tab is the button becomes the active one (a
// click in the Sketch Palette where it is a window of its own): the button
// does not take the keyboard, whose Space is the sketch tool's; Tab gives it
// (mitcad#7863).
void activatedTests(QToolButton* button) {
  QWidget card;
  auto* rows = new QVBoxLayout(&card);
  rows->addWidget(button);
  card.show();
  card.activateWindow();
  flush();
  CHECK(QApplication::activeWindow() == &card);
  CHECK(card.focusWidget() == nullptr);
  CHECK(!button->hasFocus());
  pressTab(&card);
  CHECK(button->hasFocus());
}

// Shown only while it has the keyboard, as the orientation cube's handle: it
// is hidden by the time the keyboard has moved.
class HidesWhenLeft : public QLineEdit {
protected:
  void focusOutEvent(QFocusEvent* event) override {
    QLineEdit::focusOutEvent(event);
    hide();
  }
};

// Keeps a widget's focus events from it: it becomes its window's focus widget
// and hears nothing of it.
class EatsFocusIn : public QObject {
protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    return event->type() == QEvent::FocusIn || QObject::eventFilter(watched, event);
  }
};

// A card's field that goes while it has the keyboard (mitcad#7660: Move/Copy's
// X once Move Type is Point to Point): Qt hands the keyboard on in the Tab
// order, and the button after the field (a settings button, a choice's tile)
// does not take it, so that Return is the card's OK and presses no button.
void handedOnTests(QToolButton* button) {
  QWidget card;
  auto* rows = new QVBoxLayout(&card);
  auto* field = new QLineEdit;
  auto* second = new QLineEdit;
  auto* handle = new HidesWhenLeft;
  handle->hide();
  rows->addWidget(field);
  rows->addWidget(second);
  rows->addWidget(handle);
  rows->addWidget(button);
  QWidget::setTabOrder(field, second);
  QWidget::setTabOrder(second, handle);
  QWidget::setTabOrder(handle, button);
  card.show();
  card.activateWindow();
  flush();
  const auto returnIsTheCards = [&card, button](const char* after) {
    if (button->hasFocus() || card.focusWidget() == button) {
      // Which case it is, and whether the button counts as given by the user.
      std::fprintf(stderr, "preference_links.cpp: %s after %s: focus %d, active window %d, given %d, platform %s\n",
                   button->metaObject()->className(), after, int(button->hasFocus()),
                   int(QApplication::activeWindow() == &card), int(button->property("mitcadKeyboardGiven").toBool()),
                   qPrintable(QGuiApplication::platformName()));
    }
    CHECK(!button->hasFocus());
    CHECK(card.focusWidget() != button);
    QWidget* receiver = card.focusWidget() != nullptr ? card.focusWidget() : &card;
    QKeyEvent shortcut(QEvent::ShortcutOverride, Qt::Key_Return, Qt::NoModifier);
    shortcut.ignore();
    QCoreApplication::sendEvent(receiver, &shortcut);
    CHECK(!shortcut.isAccepted());
  };

  field->setFocus(Qt::OtherFocusReason);
  CHECK(field->hasFocus());
  // Through the next field, hidden in turn (X, then Y).
  field->hide();
  CHECK(second->hasFocus());
  second->hide();
  flush();
  returnIsTheCards("hidden fields");

  field->show();
  field->setFocus(Qt::OtherFocusReason);
  CHECK(field->hasFocus());
  field->setEnabled(false);
  flush();
  returnIsTheCards("a disabled field");

  // The user's Tab from a field that stays gives it the keyboard.
  field->setEnabled(true);
  field->setFocus(Qt::OtherFocusReason);
  pressTab(field);
  CHECK(button->hasFocus());

  // So does Tab from a widget that hides because it lost the keyboard: it
  // was shown when Tab was pressed.
  handle->show();
  handle->setFocus(Qt::OtherFocusReason);
  CHECK(handle->hasFocus());
  pressTab(handle);
  CHECK(handle->isHidden());
  CHECK(button->hasFocus());

  // The field goes while a popup has the keys (Piping's Material, whose list
  // is open as the choice hides other fields, mitcad#7863): the widget left
  // behind is the popup's, which is still there, and the popup's closing
  // gives the keyboard to the card's focus widget.
  field->setFocus(Qt::OtherFocusReason);
  CHECK(field->hasFocus());
  {
    QWidget popup(nullptr, Qt::Popup);
    auto* entries = new QLineEdit(&popup);
    entries->setFocus(Qt::OtherFocusReason);
    popup.show();
    flush();
    CHECK(QApplication::activePopupWidget() == &popup);
    CHECK(entries->hasFocus());
    field->setEnabled(false);
    popup.hide();
    flush();
  }
  returnIsTheCards("a popup");

  // It goes while another window is the active one: Qt makes the button the
  // card's focus widget without an event. It lets go while that window is
  // still the active one, and does not take it as the card comes back.
  field->setEnabled(true);
  card.activateWindow();
  field->setFocus(Qt::OtherFocusReason);
  flush();
  CHECK(field->hasFocus());
  {
    QWidget other;
    other.show();
    other.activateWindow();
    flush();
    CHECK(QApplication::activeWindow() == &other);
    field->setEnabled(false);
    CHECK(card.focusWidget() == button);
    flush();
    CHECK(QApplication::activeWindow() == &other);
    returnIsTheCards("a field that went in a window that is not active");
    other.hide();
    card.activateWindow();
    flush();
  }
  CHECK(QApplication::activeWindow() == &card);
  returnIsTheCards("another window");

  // The button becomes the active card's focus widget and no focus event
  // reaches it (mitcad#8133).
  field->setEnabled(true);
  field->setFocus(Qt::OtherFocusReason);
  flush();
  CHECK(field->hasFocus());
  {
    EatsFocusIn eater;
    button->installEventFilter(&eater);
    field->setEnabled(false);
    CHECK(card.focusWidget() == button);
    flush();
  }
  returnIsTheCards("a focus event that did not come");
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
  focusTests();
  otherWindowTests();
  activatedTests(new PreferencePageButton(QStringLiteral("sketch"), QT_TRANSLATE_NOOP("View", "Sketch")));
  activatedTests(new ChoiceTileButton([] {}));
  handedOnTests(PreferenceLinkButton::create(QLatin1String(kChoiceListsSettingsLink)));
  handedOnTests(new PreferencePageButton(QStringLiteral("sketch"), QT_TRANSLATE_NOOP("View", "Sketch")));
  handedOnTests(new ChoiceTileButton([] {}));
  showTests();
  return failures;
}
MITCAD_UNIT_TEST(preferenceLinksTests);
