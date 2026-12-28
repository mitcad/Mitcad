// SPDX-License-Identifier: MIT
// The name field of a command's panel and of the Sketch Palettes
// (mitcad#6699, GitHub mitcad/Mitcad#1925): the name OK gives for what was
// typed (FeatureName::toGive); what the field shows, its tooltip and its
// accessible name; Enter and Esc in a field with its own keys; and its
// place in the title row (TitleRowField): beside the title while there is
// room, on a line of its own in a narrow panel and with a larger text, and
// never wider than the panel was. It gets the keyboard only by a click or
// the Tab key, and its line does not change with the panel's scroll bar.
#include "AskedTexts.hpp"
#include "UnitTests.hpp"
#include "framework/FeatureName.hpp"
#include "framework/FeatureNameField.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QEvent>
#include <QEventLoop>
#include <QFocusEvent>
#include <QFont>
#include <QFrame>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QScrollArea>
#include <QScrollBar>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feature_name_field.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

FeatureName extrude(bool existing, const QString& name, const QString& defaultName) {
  FeatureName shown;
  shown.shown = true;
  shown.kind = QStringLiteral("Extrude");
  shown.existing = existing;
  shown.name = name;
  shown.defaultName = defaultName;
  return shown;
}

void givenNameTests() {
  // A new feature: nothing typed or the default name gives none (the model
  // names it); an emptied field too.
  FeatureName name = extrude(false, QStringLiteral("Extrude3"), QStringLiteral("Extrude3"));
  CHECK(name.text() == QStringLiteral("Extrude3"));
  CHECK(name.toGive().isEmpty());
  name.typed = QStringLiteral("Extrude3");
  CHECK(name.toGive().isEmpty());
  name.typed = QString();
  CHECK(name.text().isEmpty());
  CHECK(name.toGive().isEmpty());
  name.typed = QStringLiteral("  Main block ");
  CHECK(name.toGive() == QStringLiteral("Main block"));
  // An existing one: its own name again gives none; emptied, or spaces
  // alone, its default name.
  name = extrude(true, QStringLiteral("Main block"), QStringLiteral("Extrude3"));
  name.typed = QStringLiteral("Main block");
  CHECK(name.toGive().isEmpty());
  name.typed = QStringLiteral("  ");
  CHECK(name.toGive() == QStringLiteral("Extrude3"));
  name = extrude(true, QStringLiteral("Extrude3"), QStringLiteral("Extrude3"));
  name.typed = QString();
  CHECK(name.toGive().isEmpty());
  // A panel that names nothing.
  name.shown = false;
  name.typed = QStringLiteral("Main block");
  CHECK(name.toGive().isEmpty());
}

void press(QWidget* widget, Qt::Key key, const QString& text = {}) {
  QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier, text);
  QCoreApplication::sendEvent(widget, &event);
}

bool taken(QWidget* widget, Qt::Key key) {
  QKeyEvent offer(QEvent::ShortcutOverride, key, Qt::NoModifier);
  offer.ignore();
  QCoreApplication::sendEvent(widget, &offer);
  return offer.isAccepted();
}

void fieldTests() {
  FeatureNameField field(FeatureNameField::Keys::Own);
  QStringList typed;
  int left = 0;
  QObject::connect(&field, &FeatureNameField::nameTyped, &field, [&typed](const QString& text) { typed << text; });
  QObject::connect(&field, &FeatureNameField::left, &field, [&left] { ++left; });
  FeatureName name = extrude(true, QStringLiteral("Main block"), QStringLiteral("Extrude3"));
  field.showName(name);
  CHECK(field.text() == QStringLiteral("Main block"));
  CHECK(field.placeholderText() == QStringLiteral("Extrude3"));
  CHECK(field.accessibleName() == QStringLiteral("Extrude Main block"));
  CHECK(field.toolTip().contains(QStringLiteral("Extrude3")));
  CHECK(typed.isEmpty()); // showing it is not typing
  name.typed = QString();
  field.showName(name);
  CHECK(field.text().isEmpty());
  CHECK(field.accessibleName() == QStringLiteral("Extrude Extrude3"));
  name.typed.reset();
  field.showName(name);
  // Its keys: Enter keeps what was typed, Esc puts back what was there.
  QFocusEvent in(QEvent::FocusIn, Qt::MouseFocusReason);
  QCoreApplication::sendEvent(&field, &in);
  field.setCursorPosition(static_cast<int>(field.text().size()));
  press(&field, Qt::Key_S, QStringLiteral("s"));
  CHECK(typed == QStringList{QStringLiteral("Main blocks")});
  CHECK(taken(&field, Qt::Key_Return));
  CHECK(taken(&field, Qt::Key_Escape));
  press(&field, Qt::Key_Return);
  CHECK(left == 1);
  CHECK(field.text() == QStringLiteral("Main blocks"));
  press(&field, Qt::Key_Escape);
  CHECK(left == 2);
  CHECK(field.text() == QStringLiteral("Main block"));
  CHECK(typed.last() == QStringLiteral("Main block"));
  // A panel's field leaves Enter and Esc to the panel's OK and Cancel.
  FeatureNameField panels(FeatureNameField::Keys::Panel);
  CHECK(!taken(&panels, Qt::Key_Return));
  CHECK(!taken(&panels, Qt::Key_Escape));
  // Several features: empty and disabled in its place; one again, the text
  // is back.
  name.typed = QStringLiteral("Main block");
  name.shown = false;
  name.several = true;
  field.showName(name);
  CHECK(!field.isHidden());
  CHECK(!field.isEnabled());
  CHECK(field.text().isEmpty());
  CHECK(field.accessibleName() == QStringLiteral("Extrude"));
  CHECK(name.toGive().isEmpty());
  name.shown = true;
  name.several = false;
  field.showName(name);
  CHECK(field.isEnabled());
  CHECK(field.text() == QStringLiteral("Main block"));
  name.shown = false;
  field.showName(name);
  CHECK(field.isHidden());
}

// The tooltip with the default name, and before it is known (a Projected
// Curve without its picks): each a whole text of its own in the catalogues,
// and its place takes only a name (mitcad#7153).
void tooltipTests() {
  struct Case {
    bool sketch;
    QString defaultName;
    QString text;    // looked up in the catalogues
    QString tooltip; // shown
  };
  const QString feature = QStringLiteral("The feature's name in the Browser and on the timeline. Empty: ");
  const QString sketch = QStringLiteral("The sketch's name in the Browser and on the timeline. Empty: ");
  const QString place = QStringLiteral("%1");
  const QString unknown = QStringLiteral("its default name");
  const QString extrude3 = QStringLiteral("Extrude3");
  const QString sketch1 = QStringLiteral("Sketch1");
  const Case cases[] = {
      {false, extrude3, feature + place, feature + extrude3},
      {false, QString(), feature + unknown, feature + unknown},
      {true, sketch1, sketch + place, sketch + sketch1},
      {true, QString(), sketch + unknown, sketch + unknown},
  };
  AskedTexts asked;
  for (const Case& each : cases) {
    FeatureName name = extrude(false, each.defaultName, each.defaultName);
    name.sketch = each.sketch;
    CHECK(FeatureNameField::tooltipOf(name) == each.tooltip);
    CHECK(asked.take() == QStringList{each.text}); // one lookup: no translated piece in it
  }
}

bool reachedByTab(const QWidget& widget) { return (widget.focusPolicy() & Qt::TabFocus) == Qt::TabFocus; }

// Qt gives the keyboard by itself, when the widget that has it goes, only to
// one that Tab reaches: the field is one just while a Tab press is handled.
void keyboardTests() {
  QWidget host;
  auto* column = new QVBoxLayout(&host);
  auto* other = new QToolButton;
  column->addWidget(other);
  auto* field = new FeatureNameField(FeatureNameField::Keys::Panel);
  column->addWidget(field);
  field->showName(extrude(false, QStringLiteral("Extrude3"), QStringLiteral("Extrude3")));
  host.show();
  CHECK(!reachedByTab(*field));
  CHECK((field->focusPolicy() & Qt::ClickFocus) == Qt::ClickFocus);
  press(other, Qt::Key_S, QStringLiteral("s"));
  CHECK(!reachedByTab(*field));
  press(other, Qt::Key_Tab);
  CHECK(reachedByTab(*field));
  for (int turn = 0; turn < 100 && reachedByTab(*field); ++turn) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  CHECK(!reachedByTab(*field));
  // Not in sight or disabled: not even then.
  field->setEnabled(false);
  press(other, Qt::Key_Tab);
  CHECK(!reachedByTab(*field));
}

void placeTests() {
  QWidget host;
  auto* column = new QVBoxLayout(&host);
  auto* row = new QHBoxLayout;
  auto* title = new QLabel(QStringLiteral("Rectangular Pattern"));
  auto* help = new QToolButton;
  row->addWidget(title, 1);
  row->addWidget(help);
  column->addLayout(row);
  auto* below = new QLabel(QStringLiteral("Below"));
  column->addWidget(below);
  // Shown as far as the layout asks: the host itself stays out of sight.
  for (QWidget* widget : {static_cast<QWidget*>(title), static_cast<QWidget*>(help), static_cast<QWidget*>(below)}) {
    widget->show();
  }
  host.ensurePolished();
  const int before = column->minimumSize().width();
  auto* field = new FeatureNameField(FeatureNameField::Keys::Panel, &host);
  auto* place = new TitleRowField(&host, row, column, title, 1, field);
  field->showName(extrude(false, QStringLiteral("Extrude3"), QStringLiteral("Extrude3")));
  // It asks for no width of its own: at most the row's spacing more.
  CHECK(column->minimumSize().width() <= before + row->spacing());
  // Room beside the title.
  host.resize(before + field->minimumSizeHint().width() * 2, 200);
  place->place();
  CHECK(place->beside());
  CHECK(row->indexOf(field) == row->indexOf(title) + 1);
  column->activate();
  CHECK(field->width() >= field->minimumSizeHint().width());
  CHECK(title->width() >= title->sizeHint().width());
  // A narrow panel: under the row, as wide as the panel, above the rest.
  host.resize(before + 8, 200);
  place->place();
  CHECK(!place->beside());
  CHECK(row->indexOf(field) < 0);
  CHECK(column->indexOf(field) == 1);
  column->activate();
  CHECK(field->width() > host.width() / 2);
  // Wide again, then a larger text at the same width.
  const int wide = before + field->minimumSizeHint().width() + 24;
  host.resize(wide, 200);
  place->place();
  CHECK(place->beside());
  QFont larger = host.font();
  larger.setPointSizeF(24.0);
  host.setFont(larger);
  place->place();
  CHECK(!place->beside());
  // Hidden: the title has its stretch back and the row is as it was.
  FeatureName none;
  field->showName(none);
  place->place();
  CHECK(row->stretch(row->indexOf(title)) == 1);
}

// The layouts and the scroll bar in their places.
void settle() {
  for (int turn = 0; turn < 4; ++turn) {
    QCoreApplication::processEvents();
  }
}

// In a panel that scrolls, the field's line is the same with the scroll bar
// and without it: a bar that comes with a longer panel moves no row.
void scrollBarTests() {
  QScrollArea area;
  area.setWidgetResizable(true);
  area.setFrameShape(QFrame::NoFrame);
  area.setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  auto* host = new QWidget;
  auto* column = new QVBoxLayout(host);
  auto* row = new QHBoxLayout;
  auto* title = new QLabel(QStringLiteral("Print Regions"));
  auto* help = new QToolButton;
  row->addWidget(title, 1);
  row->addWidget(help);
  column->addLayout(row);
  auto* below = new QWidget;
  column->addWidget(below);
  auto* field = new FeatureNameField(FeatureNameField::Keys::Panel, host);
  auto* place = new TitleRowField(host, row, column, title, 1, field);
  field->showName(extrude(false, QStringLiteral("PrintRegions1"), QStringLiteral("PrintRegions1")));
  area.setWidget(host);
  area.resize(600, 300);
  area.show();
  settle();
  CHECK(place->beside());
  // The narrowest panel with the field beside its title.
  int narrowest = 600;
  while (narrowest > 100 && place->beside()) {
    area.resize(--narrowest, 300);
    settle();
  }
  CHECK(!place->beside());
  for (const int width : {narrowest, narrowest + 1}) {
    const bool beside = width > narrowest;
    below->setMinimumHeight(0);
    area.resize(width, 300);
    settle();
    CHECK(area.verticalScrollBar()->maximum() == 0);
    CHECK(place->beside() == beside);
    below->setMinimumHeight(1000);
    settle();
    CHECK(area.verticalScrollBar()->maximum() > 0);
    CHECK(place->beside() == beside);
  }
}

} // namespace

int featureNameFieldTests() {
  failures = 0;
  givenNameTests();
  fieldTests();
  tooltipTests();
  keyboardTests();
  placeTests();
  scrollBarTests();
  return failures;
}
MITCAD_UNIT_TEST(featureNameFieldTests);
