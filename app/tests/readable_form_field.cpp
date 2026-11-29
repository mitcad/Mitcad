// SPDX-License-Identifier: MIT
// A command panel's form value fields (mitcad#2688, GitHub
// mitcad/Mitcad#784, framework/ReadableFieldBox): rows as the Hole panel's
// countersink, each a label with its parameter's name and a value field
// with the step buttons (a widget action, as ParameterField's), fx and, on
// the typed diameters, the size's mark; the form wraps long rows as the
// command panel's does.
//   - The readable width counts a widget action's widget as the room the
//     line edit gives it, as wide as a button's, not its own size hint.
//   - At a width where the longest label and its field do not fit side by
//     side: that field under its label, every field at least its readable
//     width, every label whole, every row either beside or under.
//   - Each value (7 mm, 6.25 mm, 12.50 mm, 125.50 mm) shown whole: with
//     the caret at its end the text is not scrolled, and the caret stands
//     before the field's first button.
//   - The same with a larger font, with a long label, and with the mark
//     hidden again (the field's minimum follows its buttons).
//   - Wide: every row beside its label, the fields in one column.
// On Qt's offscreen platform.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <vector>

#include <QAction>
#include <QApplication>
#include <QCoreApplication>
#include <QEvent>
#include <QFont>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QVBoxLayout>
#include <QWidget>
#include <QWidgetAction>

#include "framework/ListLineLayout.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "readable_form_field.cpp:%d: check failed: %s (%s)\n", line, expression,
                 qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

using mitcad::ListLineLayout;
using mitcad::ReadableFieldBox;

const QString kSample = QStringLiteral("000.00 mm");
constexpr int kSpacing = 10; // the Floating panel's form

struct Row {
  QLabel* label = nullptr;
  ReadableFieldBox* box = nullptr;
  QLineEdit* edit = nullptr;
  QAction* mark = nullptr;
};

// A value field as the command panel makes one: the line edit with its step
// buttons (a widget action without a size hint of its own) and fx, a mark
// where asked, the note under it, in a box that keeps the sample readable.
Row makeRow(QFormLayout& form, const QString& label, const QString& text, bool marked) {
  Row row;
  row.label = new QLabel(label);
  row.box = new ReadableFieldBox;
  auto* column = new QVBoxLayout(row.box);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(1);
  row.edit = new QLineEdit(text);
  auto* steps = new QWidgetAction(row.edit);
  steps->setDefaultWidget(new QWidget(row.edit));
  row.edit->addAction(steps, QLineEdit::TrailingPosition);
  row.edit->addAction(new QAction(QStringLiteral("fx"), row.edit), QLineEdit::TrailingPosition);
  if (marked) {
    row.mark = new QAction(QStringLiteral("Reset to size"), row.edit);
    row.edit->addAction(row.mark, QLineEdit::TrailingPosition);
  }
  column->addWidget(row.edit);
  auto* note = new QLabel;
  note->setWordWrap(true);
  note->hide();
  column->addWidget(note);
  row.box->setReadable(row.edit, kSample, &form);
  form.addRow(row.label, row.box);
  return row;
}

void settle(QWidget& host, int width) {
  host.resize(width, 600);
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    if (host.layout() != nullptr) {
      host.layout()->activate();
    }
  }
}

QString rectText(const QWidget* widget) {
  return QStringLiteral("%1,%2 %3x%4").arg(widget->x()).arg(widget->y()).arg(widget->width()).arg(widget->height());
}

bool sideBySide(const Row& row) {
  const QRect label = row.label->geometry();
  const QRect box = row.box->geometry();
  return box.left() > label.right() && box.top() <= label.bottom() && label.top() <= box.bottom();
}

bool under(const Row& row) { return row.box->geometry().top() > row.label->geometry().bottom(); }

// The caret's x at a position of the edit's text, as painted (painting
// scrolls the text to the caret).
int caretX(QLineEdit* edit, int position) {
  edit->setCursorPosition(position);
  (void)edit->grab();
  return edit->inputMethodQuery(Qt::ImCursorRectangle).toRect().left();
}

// The left end of the field's first shown button.
int firstButton(const QLineEdit* edit) {
  int left = edit->width();
  for (const QWidget* child : edit->findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (child->isVisibleTo(edit) && child->x() > edit->width() / 2) {
      left = std::min(left, child->x());
    }
  }
  return left;
}

// Every field at least its readable width, every label whole, every row
// beside or under its label, and each value shown whole.
void checkRows(const QString& where, const std::vector<Row>& rows) {
  for (const Row& row : rows) {
    const QString name = row.label->text();
    const int readable = row.box->readableWidth();
    CHECK(readable > 0, QStringLiteral("%1: %2 has no readable width").arg(where, name));
    CHECK(row.edit->width() >= readable,
          QStringLiteral("%1: %2's field %3 wide, readable at %4").arg(where, name).arg(row.edit->width()).arg(readable));
    CHECK(row.label->width() >= row.label->sizeHint().width(),
          QStringLiteral("%1: %2's label %3 of %4").arg(where, name).arg(row.label->width()).arg(row.label->sizeHint().width()));
    CHECK(sideBySide(row) || under(row),
          QStringLiteral("%1: %2's field at %3, its label at %4").arg(where, name, rectText(row.box), rectText(row.label)));
    const QString kept = row.edit->text();
    for (const QString& value : {QStringLiteral("7 mm"), QStringLiteral("6.25 mm"), QStringLiteral("12.50 mm"),
                                 QStringLiteral("125.50 mm")}) {
      row.edit->setText(value);
      const int start = caretX(row.edit, 0);
      const int end = caretX(row.edit, static_cast<int>(value.size()));
      const int advance = row.edit->fontMetrics().horizontalAdvance(value);
      CHECK(end - start >= advance - 1,
            QStringLiteral("%1: %2 scrolls \"%3\" (caret %4 to %5, the text %6 wide)").arg(where, name, value).arg(start).arg(end).arg(advance));
      CHECK(end < firstButton(row.edit),
            QStringLiteral("%1: %2's caret after \"%3\" at %4, its first button at %5").arg(where, name, value).arg(end).arg(firstButton(row.edit)));
    }
    row.edit->setText(kept);
    row.edit->setCursorPosition(0);
  }
}

void readableTests() {
  // A widget action takes the room of a button.
  {
    QLineEdit buttons(QStringLiteral("1"));
    buttons.addAction(new QAction(QStringLiteral("+"), &buttons), QLineEdit::TrailingPosition);
    buttons.addAction(new QAction(QStringLiteral("fx"), &buttons), QLineEdit::TrailingPosition);
    QLineEdit widget(QStringLiteral("1"));
    auto* steps = new QWidgetAction(&widget);
    steps->setDefaultWidget(new QWidget(&widget));
    widget.addAction(steps, QLineEdit::TrailingPosition);
    widget.addAction(new QAction(QStringLiteral("fx"), &widget), QLineEdit::TrailingPosition);
    CHECK(ListLineLayout::readableWidth(&widget, kSample) == ListLineLayout::readableWidth(&buttons, kSample),
          QStringLiteral("step buttons %1, a button %2")
              .arg(ListLineLayout::readableWidth(&widget, kSample))
              .arg(ListLineLayout::readableWidth(&buttons, kSample)));
    CHECK(ListLineLayout::readableWidth(&widget, kSample) > widget.fontMetrics().horizontalAdvance(kSample),
          QStringLiteral("readable %1").arg(ListLineLayout::readableWidth(&widget, kSample)));
  }

  QWidget host;
  auto* layout = new QFormLayout(&host);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  layout->setRowWrapPolicy(QFormLayout::WrapLongRows);
  layout->setHorizontalSpacing(kSpacing);
  layout->setVerticalSpacing(8);
  std::vector<Row> rows = {makeRow(*layout, QStringLiteral("Diameter (d10)"), QStringLiteral("7 mm"), true),
                           makeRow(*layout, QStringLiteral("Depth (d11)"), QStringLiteral("6 mm"), false),
                           makeRow(*layout, QStringLiteral("Countersink Diameter (d12)"), QStringLiteral("12.50 mm"), true)};
  const Row& depth = rows[1];
  const Row& countersink = rows[2];
  host.resize(800, 600);
  host.show();
  QCoreApplication::processEvents(QEventLoop::AllEvents, 20);

  // Wide: every row beside its label, the fields in one column.
  settle(host, 800);
  checkRows(QStringLiteral("wide"), rows);
  for (const Row& row : rows) {
    CHECK(sideBySide(row) && row.box->x() == rows[0].box->x(),
          QStringLiteral("wide: %1's field at %2").arg(row.label->text(), rectText(row.box)));
  }

  // Narrow: Countersink Diameter's label and its readable field do not fit
  // beside each other; the field goes under its label.
  const int readable = countersink.box->readableWidth();
  const int narrow = countersink.label->sizeHint().width() + kSpacing + readable - 20;
  CHECK(narrow >= readable + 20, QStringLiteral("narrow %1, readable %2").arg(narrow).arg(readable));
  settle(host, narrow);
  {
    const QString where = QStringLiteral("narrow at %1").arg(narrow);
    checkRows(where, rows);
    CHECK(under(countersink), QStringLiteral("%1: the countersink's field at %2, its label at %3")
                                  .arg(where, rectText(countersink.box), rectText(countersink.label)));
    if (depth.label->sizeHint().width() + kSpacing + depth.box->readableWidth() <= narrow &&
        rows[0].label->sizeHint().width() + kSpacing + rows[0].box->readableWidth() <= narrow) {
      CHECK(sideBySide(depth), QStringLiteral("%1: Depth's field at %2, beside it fits").arg(where, rectText(depth.box)));
    }
  }

  // The mark hidden: the field needs less, and still shows its value whole.
  const int marked = countersink.box->minimumSizeHint().width();
  countersink.mark->setVisible(false);
  countersink.edit->updateGeometry();
  countersink.box->updateGeometry();
  settle(host, narrow);
  CHECK(countersink.box->minimumSizeHint().width() < marked,
        QStringLiteral("without the mark %1, with it %2").arg(countersink.box->minimumSizeHint().width()).arg(marked));
  checkRows(QStringLiteral("narrow without the mark at %1").arg(narrow), rows);
  countersink.mark->setVisible(true);
  countersink.edit->updateGeometry();
  countersink.box->updateGeometry();

  // A larger font (a larger Text size) in the same width, and a long label
  // (a translation).
  QFont larger = host.font();
  if (larger.pointSizeF() > 0) {
    larger.setPointSizeF(larger.pointSizeF() * 1.5);
  } else {
    larger.setPixelSize(larger.pixelSize() * 3 / 2);
  }
  host.setFont(larger);
  settle(host, std::max(narrow, countersink.box->readableWidth() + 8));
  checkRows(QStringLiteral("a larger font at %1").arg(host.width()), rows);
  host.setFont(QFont());
  countersink.label->setText(QStringLiteral("Diameter of the countersink at the top (d12)"));
  settle(host, std::max(narrow, countersink.label->sizeHint().width()));
  checkRows(QStringLiteral("a long label at %1").arg(host.width()), rows);
  CHECK(under(countersink), QStringLiteral("a long label: the countersink's field at %1, its label at %2")
                                .arg(rectText(countersink.box), rectText(countersink.label)));
  host.hide();
}

} // namespace

int readableFormFieldTests() {
  failures = 0;
  readableTests();
  return failures;
}
MITCAD_UNIT_TEST(readableFormFieldTests);
