// SPDX-License-Identifier: MIT
// A check box and its label on one line where a tool card's rows are under
// their labels (mitcad#6893, framework/CheckRow.hpp): Place Component's rows
// in a form laid out as the command panel's (CommandPanel.cpp's
// PanelFormLayout), stacked on a 262 px card, on their lines on a wide one,
// and stacked again. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/CheckRow.hpp"

#include <cstdio>
#include <cstdlib>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QPushButton>
#include <QSize>
#include <QSizePolicy>
#include <QString>
#include <QVBoxLayout>
#include <QVector>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "check_row.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

class PanelForm : public QFormLayout {
public:
  QSize minimumSize() const override { return {0, QFormLayout::minimumSize().height()}; }
};

// A row as CommandPanel::createRow makes it: the label, and the control in
// a box of its own.
struct Row {
  QLabel* label = nullptr;
  QWidget* field = nullptr;
  QWidget* control = nullptr;
};

struct Card {
  QWidget window;
  QFormLayout* form = nullptr;
  QVector<Row> values;
  QVector<Row> checks;

  Card() {
    auto* page = new QVBoxLayout(&window);
    page->setContentsMargins(8, 8, 8, 8);
    form = new PanelForm;
    form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    form->setRowWrapPolicy(QFormLayout::WrapLongRows);
    form->setVerticalSpacing(8);
    form->setHorizontalSpacing(10);
    page->addLayout(form);
    page->addStretch(1);
    values << add(QStringLiteral("Place On"), new QPushButton(QStringLiteral("None")));
    values << add(QStringLiteral("Mount Frame"), new QComboBox);
    values << add(QStringLiteral("Rotate"), new QLineEdit(QStringLiteral("0 deg")));
    values << add(QStringLiteral("Offset"), new QLineEdit(QStringLiteral("0 mm")));
    for (const QString& text : {QStringLiteral("Flip"), QStringLiteral("Show Origins"),
                                QStringLiteral("Modeled Threads")}) {
      auto* box = new QCheckBox;
      box->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
      checks << add(text, box);
      checks.last().label->setToolTip(QStringLiteral("About %1").arg(text));
    }
  }

  Row add(const QString& text, QWidget* control) {
    Row row;
    row.label = new QLabel(text);
    row.field = new QWidget;
    row.control = control;
    auto* column = new QVBoxLayout(row.field);
    column->setContentsMargins(0, 0, 0, 0);
    column->setSpacing(1);
    column->addWidget(control);
    form->addRow(row.label, row.field);
    return row;
  }

  static QCheckBox* box(const Row& row) { return static_cast<QCheckBox*>(row.control); }

  // The card `width` wide, its rows laid out as
  // CommandPanel::applyInputColumns lays them.
  void lay(int width, bool stacked) {
    window.resize(width, 700);
    form->setRowWrapPolicy(stacked ? QFormLayout::WrapAllRows : QFormLayout::WrapLongRows);
    for (const Row& row : checks) {
      mitcad::setCheckTextBeside(*form, *row.label, *row.field, *box(row), stacked);
    }
    window.show();
    for (int i = 0; i < 10; ++i) {
      QCoreApplication::sendPostedEvents();
      QCoreApplication::processEvents();
    }
  }

  QPoint at(const QWidget* widget) const { return widget->mapTo(&window, QPoint(0, 0)); }
};

void click(QWidget* widget, const QPoint& at) {
  for (const QEvent::Type type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
    const Qt::MouseButtons held = type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton;
    QMouseEvent event(type, QPointF(at), QPointF(widget->mapToGlobal(at)), Qt::LeftButton, held, Qt::NoModifier);
    QCoreApplication::sendEvent(widget, &event);
  }
}

// The rows under their labels: each value under its label, each check box
// one line, its label's text beside the box at the fields' left edge.
void expectStacked(const Card& card) {
  for (const Row& row : card.values) {
    CHECK(row.label->isVisible());
    CHECK(card.at(row.label).y() + row.label->height() <= card.at(row.field).y());
  }
  const int left = card.at(card.values.first().field).x();
  for (const Row& row : card.checks) {
    if (row.field->isHidden()) {
      continue;
    }
    const QCheckBox* box = Card::box(row);
    CHECK(!row.label->isVisible()); // its text once
    CHECK(box->text() == row.label->text());
    CHECK(box->toolTip() == row.label->toolTip());
    CHECK(std::abs(card.at(box).x() - left) <= 1);
    CHECK(box->width() >= box->sizeHint().width()); // the text whole
    CHECK(row.field->height() == box->sizeHint().height());
    CHECK(row.field->height() < 2 * box->fontMetrics().height());
  }
}

// The rows on their lines: the labels in their column, the boxes, without a
// text, where the other fields start.
void expectInLine(const Card& card) {
  const int left = card.at(card.values.first().field).x();
  for (const QVector<Row>& rows : {card.values, card.checks}) {
    for (const Row& row : rows) {
      if (row.field->isHidden()) {
        continue;
      }
      CHECK(row.label->isVisible());
      CHECK(card.at(row.label).x() + row.label->width() <= card.at(row.field).x());
      CHECK(card.at(row.label).y() < card.at(row.field).y() + row.field->height());
      CHECK(card.at(row.field).y() < card.at(row.label).y() + row.label->height());
      CHECK(std::abs(card.at(row.field).x() - left) <= 1);
    }
  }
  for (const Row& row : card.checks) {
    CHECK(Card::box(row)->text().isEmpty());
  }
}

} // namespace

int checkRowTests() {
  failures = 0;
  constexpr int kNarrow = 262;
  constexpr int kWide = 520;
  Card card;
  const Row& flip = card.checks.at(0);
  const Row& threads = card.checks.at(2);
  QCheckBox* flipBox = Card::box(flip);

  card.lay(kNarrow, true);
  expectStacked(card);
  // A click on the label's text, right of the box, turns it on.
  int toggled = 0;
  QObject::connect(flipBox, &QCheckBox::clicked, flipBox, [&toggled] { ++toggled; });
  const int alone = mitcad::checkBoxAloneWidth(*flipBox);
  CHECK(alone > 0 && alone < flipBox->width());
  click(flipBox, QPoint(flipBox->width() - 4, flipBox->height() / 2));
  CHECK(toggled == 1);
  CHECK(flipBox->isChecked());

  // Wider: the label column again, the box still on.
  card.lay(kWide, false);
  expectInLine(card);
  CHECK(flipBox->isChecked());
  CHECK(mitcad::checkBoxAloneWidth(*flipBox) == alone);
  // Laid out so already: nothing moves.
  CHECK(!mitcad::setCheckTextBeside(*card.form, *flip.label, *flip.field, *flipBox, false));

  // An input hidden meanwhile (Modeled Threads of a component without
  // threads) stays hidden in both, and shows as its row is laid out then.
  card.form->setRowVisible(threads.field, false);
  card.lay(kNarrow, true);
  expectStacked(card);
  CHECK(flipBox->isChecked());
  CHECK(!threads.field->isVisible() && !threads.label->isVisible());
  card.lay(kWide, false);
  expectInLine(card);
  CHECK(!threads.field->isVisible() && !threads.label->isVisible());
  card.lay(kNarrow, true);
  card.form->setRowVisible(threads.field, true);
  card.lay(kNarrow, true);
  CHECK(threads.field->isVisible());
  expectStacked(card);
  card.lay(kWide, false);
  expectInLine(card);

  // Turned off again by its label on the narrow card.
  card.lay(kNarrow, true);
  click(flipBox, QPoint(flipBox->width() - 4, flipBox->height() / 2));
  CHECK(!flipBox->isChecked());
  return failures;
}

MITCAD_UNIT_TEST(checkRowTests);
