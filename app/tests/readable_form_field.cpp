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
//   - Turn Roughing's Feed per Revolution at 0.3 mm and Limit Z+ at
//     -780 mm (mitcad#2759, GitHub mitcad/Mitcad#835): whole beside their
//     labels with the caret anywhere; a signed value wider than the
//     ordinary one (-1234.56 mm) under its label and whole, beside again
//     when narrower; every such value of one digit repeated counted as
//     itself (the widest value measured with the font's widest digit,
//     mitcad#2835); a formula counted as the widest value; wide, beside.
//   - A field without a line edit (a selection's button, mitcad#6089)
//     whose box counts the form's spacing: at every width whole, beside its
//     label where both and the spacing fit, under it a pixel narrower and
//     beside a longer label (a longer translation).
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
#include <QFontMetrics>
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
    // Diameter and Depth have shorter labels: their fields still fit beside.
    CHECK(depth.label->sizeHint().width() + kSpacing + depth.box->readableWidth() <= narrow &&
              rows[0].label->sizeHint().width() + kSpacing + rows[0].box->readableWidth() <= narrow,
          QStringLiteral("%1: Diameter and Depth fit beside their labels").arg(where));
    CHECK(sideBySide(depth), QStringLiteral("%1: Depth's field at %2, beside it fits").arg(where, rectText(depth.box)));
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

// The field's own text whole wherever the caret stands (mitcad#2759): at
// its start, in its middle and at its end the text is not scrolled, and the
// caret stays before the field's first button.
void checkShownWhole(const QString& where, const Row& row) {
  const QString value = row.edit->text();
  const int length = static_cast<int>(value.size());
  const int advance = row.edit->fontMetrics().horizontalAdvance(value);
  const int start = caretX(row.edit, 0);
  const int middle = caretX(row.edit, length / 2);
  const int end = caretX(row.edit, length);
  CHECK(end - start >= advance - 1 && middle >= start && middle <= end,
        QStringLiteral("%1: %2 scrolls \"%3\" (caret %4, %5, %6, the text %7 wide)")
            .arg(where, row.label->text(), value)
            .arg(start)
            .arg(middle)
            .arg(end)
            .arg(advance));
  CHECK(end < firstButton(row.edit), QStringLiteral("%1: %2's caret after \"%3\" at %4, its first button at %5")
                                         .arg(where, row.label->text(), value)
                                         .arg(end)
                                         .arg(firstButton(row.edit)));
}

// Turn Roughing's rows in the Floating card (mitcad#2759, GitHub
// mitcad/Mitcad#835): Feed per Revolution at 0.3 mm and Limit Z+ at
// -780 mm, each with its step buttons and fx, in a form that wraps long
// rows.
//   - Both values are no wider than the ordinary value (000.00 mm) the
//     shared rule keeps whole (mitcad#2688): at a width where each field
//     has just that beside the longer label, both stay beside their labels
//     and show whole with the caret anywhere, and while the other field has
//     the keyboard.
//   - A signed value wider than that (-1234.56 mm) counts instead: the
//     limit goes under its label and shows whole; back at -780 mm it is
//     beside its label again.
//   - A text longer than the widest value (a formula) counts as the widest
//     value: under its label, its minimum within the card.
//   - Wide (the Docked panel dragged wider): both beside their labels with
//     the wide value too.
const QString kWidest = QStringLiteral("-0000.000 mm");

void signedLimitTests() {
  QWidget host;
  auto* layout = new QFormLayout(&host);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  layout->setRowWrapPolicy(QFormLayout::WrapLongRows);
  layout->setHorizontalSpacing(kSpacing);
  layout->setVerticalSpacing(8);
  std::vector<Row> rows = {makeRow(*layout, QStringLiteral("Feed per Revolution"), QStringLiteral("0.3 mm"), false),
                           makeRow(*layout, QStringLiteral("Limit Z+"), QStringLiteral("-780 mm"), false)};
  for (const Row& row : rows) {
    row.box->setReadable(row.edit, kSample, layout, kWidest);
  }
  const Row& feed = rows[0];
  const Row& limit = rows[1];
  host.resize(800, 600);
  host.show();
  QCoreApplication::processEvents(QEventLoop::AllEvents, 20);

  // The reported values measure as the ordinary value: the shared rule
  // already keeps them whole.
  for (const Row& row : rows) {
    CHECK(row.box->readableText() == kSample,
          QStringLiteral("%1 at \"%2\" measured as \"%3\"").arg(row.label->text(), row.edit->text(), row.box->readableText()));
  }

  // Just the ordinary value's room beside the longer label.
  const int labels = std::max(feed.label->sizeHint().width(), limit.label->sizeHint().width());
  const int sampleRoom = std::max(ListLineLayout::readableWidth(feed.edit, kSample),
                                  ListLineLayout::readableWidth(limit.edit, kSample));
  const int narrow = labels + kSpacing + sampleRoom + 2;
  const QString wide = QStringLiteral("-1234.56 mm");
  const int wideRoom = ListLineLayout::readableWidth(limit.edit, wide);
  CHECK(wideRoom > sampleRoom + 2, QStringLiteral("%1 needs %2, the sample %3").arg(wide).arg(wideRoom).arg(sampleRoom));
  CHECK(narrow >= wideRoom + kSpacing,
        QStringLiteral("narrow %1, %2 needs %3 under its label").arg(narrow).arg(wide).arg(wideRoom));
  settle(host, narrow);
  {
    const QString where = QStringLiteral("0.3 mm and -780 mm at %1").arg(narrow);
    checkRows(where, rows);
    feed.edit->setText(QStringLiteral("0.3 mm"));
    limit.edit->setText(QStringLiteral("-780 mm"));
    settle(host, narrow);
    for (const Row& row : rows) {
      CHECK(sideBySide(row), QStringLiteral("%1: %2's field at %3, its label at %4")
                                 .arg(where, row.label->text(), rectText(row.box), rectText(row.label)));
      checkShownWhole(where, row);
    }
    // The keyboard in one field, then in the other.
    feed.edit->setFocus();
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    checkShownWhole(where + QStringLiteral(", the feed focused"), limit);
    limit.edit->setFocus();
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    checkShownWhole(where + QStringLiteral(", the limit focused"), feed);
    checkShownWhole(where + QStringLiteral(", the limit focused"), limit);
  }

  // A signed value wider than the ordinary one: under the label, whole.
  limit.edit->setText(wide);
  settle(host, narrow);
  {
    const QString where = QStringLiteral("%1 at %2").arg(wide).arg(narrow);
    CHECK(limit.box->readableText() == wide, QStringLiteral("%1: measured as \"%2\"").arg(where, limit.box->readableText()));
    CHECK(limit.edit->width() >= wideRoom,
          QStringLiteral("%1: the limit's field %2 wide, readable at %3").arg(where).arg(limit.edit->width()).arg(wideRoom));
    CHECK(under(limit), QStringLiteral("%1: the limit's field at %2, its label at %3")
                            .arg(where, rectText(limit.box), rectText(limit.label)));
    CHECK(sideBySide(feed), QStringLiteral("%1: the feed's field at %2").arg(where, rectText(feed.box)));
    checkShownWhole(where, limit);
    checkShownWhole(where, feed);
  }

  // Every signed value of four digits and two decimals counts as itself,
  // whichever digits it has: the widest text is measured with the font's
  // widest digit (mitcad#2835: in a font whose digits differ in width,
  // -1234.56 mm measured wider than -0000.000 mm).
  {
    const QFontMetrics metrics = limit.edit->fontMetrics();
    const QString widest = limit.box->widestText();
    CHECK(widest.size() == kWidest.size() && metrics.horizontalAdvance(widest) >= metrics.horizontalAdvance(kWidest),
          QStringLiteral("the widest text \"%1\" for \"%2\"").arg(widest, kWidest));
    for (char digit = '0'; digit <= '9'; ++digit) {
      const QString value = QStringLiteral("-%1.%2 mm").arg(QString(4, QLatin1Char(digit)), QString(2, QLatin1Char(digit)));
      limit.edit->setText(value);
      CHECK(limit.box->readableText() == value || limit.box->readableText() == kSample,
            QStringLiteral("%1: measured as \"%2\"").arg(value, limit.box->readableText()));
    }
    limit.edit->setText(wide);
    settle(host, narrow);
  }

  // Back to -780 mm: beside its label again.
  limit.edit->setText(QStringLiteral("-780 mm"));
  settle(host, narrow);
  CHECK(limit.box->readableText() == kSample, QStringLiteral("-780 mm again: measured as \"%1\"").arg(limit.box->readableText()));
  CHECK(sideBySide(limit), QStringLiteral("-780 mm again: the limit's field at %1, its label at %2")
                               .arg(rectText(limit.box), rectText(limit.label)));
  checkShownWhole(QStringLiteral("-780 mm again"), limit);

  // A formula longer than the widest value counts as the widest value.
  limit.edit->setText(QStringLiteral("part_length - 2 * clearance - 12.5 mm"));
  settle(host, narrow);
  {
    const QString where = QStringLiteral("a formula at %1").arg(narrow);
    CHECK(limit.box->readableText() == limit.box->widestText(),
          QStringLiteral("%1: measured as \"%2\"").arg(where, limit.box->readableText()));
    CHECK(under(limit), QStringLiteral("%1: the limit's field at %2").arg(where, rectText(limit.box)));
    CHECK(limit.box->minimumSizeHint().width() <= narrow,
          QStringLiteral("%1: the limit needs %2").arg(where).arg(limit.box->minimumSizeHint().width()));
    CHECK(host.minimumSizeHint().width() <= narrow,
          QStringLiteral("%1: the form needs %2").arg(where).arg(host.minimumSizeHint().width()));
  }

  // Wide: both beside their labels with the wide value too.
  limit.edit->setText(wide);
  settle(host, 800);
  for (const Row& row : rows) {
    CHECK(sideBySide(row) && row.box->x() == feed.box->x(),
          QStringLiteral("wide: %1's field at %2").arg(row.label->text(), rectText(row.box)));
    checkShownWhole(QStringLiteral("wide"), row);
  }
  host.hide();
}

// A selection's row (mitcad#6089): a button that needs a width of its own,
// in a box that counts the form's spacing.
void spacingCountedTests() {
  constexpr int kNeeds = 160;
  QWidget host;
  auto* form = new QFormLayout(&host);
  form->setContentsMargins(0, 0, 0, 0);
  form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  form->setRowWrapPolicy(QFormLayout::WrapLongRows);
  form->setHorizontalSpacing(kSpacing);
  Row row;
  row.label = new QLabel(QStringLiteral("Profile Offset"));
  row.box = new ReadableFieldBox;
  auto* column = new QVBoxLayout(row.box);
  column->setContentsMargins(0, 0, 0, 0);
  auto* button = new QWidget;
  button->setMinimumSize(kNeeds, 26);
  column->addWidget(button);
  row.box->setSpacingCounted(form);
  form->addRow(row.label, row.box);
  host.show();
  CHECK(row.box->minimumSizeHint().width() == kNeeds + kSpacing,
        QStringLiteral("the box needs %1").arg(row.box->minimumSizeHint().width()));
  const int fits = row.label->sizeHint().width() + kSpacing + kNeeds;
  for (int width = fits - kSpacing - 3; width <= fits + 3; ++width) {
    settle(host, width);
    const QString where = QStringLiteral("a selection at %1 (fits from %2): field at %3, label at %4")
                              .arg(width)
                              .arg(fits)
                              .arg(rectText(row.box), rectText(row.label));
    CHECK(width >= fits ? sideBySide(row) : under(row), where);
    CHECK(row.box->width() >= kNeeds, where);
  }
  row.label->setText(QStringLiteral("Profile Offset in a longer language"));
  settle(host, fits);
  CHECK(under(row) && row.box->width() >= kNeeds && row.label->width() >= row.label->sizeHint().width(),
        QStringLiteral("a longer label: field at %1, label at %2").arg(rectText(row.box), rectText(row.label)));
  host.hide();
}

} // namespace

int readableFormFieldTests() {
  failures = 0;
  readableTests();
  signedLimitTests();
  spacingCountedTests();
  return failures;
}
MITCAD_UNIT_TEST(readableFormFieldTests);
