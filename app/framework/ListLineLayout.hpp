// SPDX-License-Identifier: MIT
#pragma once

#include <QFormLayout>
#include <QLayout>
#include <QLineEdit>
#include <QPointer>
#include <QRect>
#include <QSize>
#include <QString>
#include <QWidget>

#include <vector>

namespace mitcad {

// The line of a command panel's list of values (mitcad#2421, GitHub
// mitcad/Mitcad#671: Fillet's Mid Radii with Set, Position and Radius; its
// Control Radii): the row's name, each value's label and field, and the
// remove button.
//   - One line while every field gets its readable width there
//     (readableWidth; its placeholder whole too, mitcad#7516), the fields
//     sharing what is left.
//   - Stacked where they do not: the name and the remove button on a line
//     of their own, then each value on a line under it, the labels in a
//     column and the fields beside them as wide as the rest of the line.
//   - Under where even that leaves a field less than its readable width (a
//     larger Text size in the narrowest panel): each field under its label,
//     across the whole width.
// A field's note (its error or its value's hint, under the line edit in
// the field) is as wide as the field and as high as its text needs, in
// every arrangement: the layout lays the fields out at their height for
// their width. The labels, the name and the remove button stand on the
// center line of their line edits (docs/ui-conventions.md, Alignment).
class ListLineLayout : public QLayout {
public:
  enum class Arrangement { OneLine, Stacked, Under };

  explicit ListLineLayout(QWidget* parent = nullptr);
  ~ListLineLayout() override;
  ListLineLayout(const ListLineLayout&) = delete;
  ListLineLayout& operator=(const ListLineLayout&) = delete;

  // The row's name at the line's start, the remove button at its end.
  void setLead(QWidget* widget);
  void setTrail(QWidget* widget);
  // A value: its label (none: the field alone), its field (the line edit
  // with its note under it) and the line edit the readable width and the
  // label's center line are of (none: the field's own minimum width and
  // top line).
  void addCell(QWidget* label, QWidget* field, QLineEdit* edit = nullptr);

  // The arrangement at a width of the layout's contents, and the one it
  // was laid out in last (OneLine before that).
  Arrangement arrangementAt(int width) const;
  Arrangement arrangement() const { return m_arranged; }
  // "one line", "stacked", "under": as the panel logs it.
  static const char* arrangementName(Arrangement arrangement);

  // The width at which a value field shows a short value whole: seven
  // digits beside its trailing buttons (the step buttons, fx, a shown
  // mark), in its font, text margins and frame; never less than its
  // minimum.
  static int readableWidth(const QLineEdit* edit);
  // The same for a text of its own (a command panel's form field: an
  // ordinary value with its unit, mitcad#2688), the caret after it
  // included.
  static int readableWidth(const QLineEdit* edit, const QString& text);

  // The width the one line needs: every item at its size hint, each field
  // at its readable width.
  int oneLineWidth() const;

  void addItem(QLayoutItem* item) override;
  QLayoutItem* itemAt(int index) const override;
  QLayoutItem* takeAt(int index) override;
  int count() const override;
  QSize sizeHint() const override;
  QSize minimumSize() const override;
  bool hasHeightForWidth() const override;
  int heightForWidth(int width) const override;
  Qt::Orientations expandingDirections() const override;
  void setGeometry(const QRect& rect) override;
  void invalidate() override;

private:
  struct Cell {
    QLayoutItem* label = nullptr;
    QLayoutItem* field = nullptr;
    QPointer<QLineEdit> edit;
  };

  // The items in itemAt's order: the lead, each cell's label and field,
  // the trail.
  std::vector<QLayoutItem*> items() const;
  int fieldNeed(const Cell& cell) const;
  int labelColumn() const;
  // Lays the items out in rect (only measures without apply); returns the
  // height used.
  int arrange(const QRect& rect, bool apply) const;
  int arrangeOneLine(const QRect& rect, bool apply) const;
  int arrangeStacked(const QRect& rect, bool under, bool apply) const;
  // The lead and the trail on a line of their own at y; returns its height
  // (0 with neither shown).
  int placeEnds(const QRect& rect, int y, bool apply) const;

  QLayoutItem* m_lead = nullptr;
  QLayoutItem* m_trail = nullptr;
  std::vector<Cell> m_cells;
  Arrangement m_arranged = Arrangement::OneLine;
  mutable int m_cachedWidth = -1;
  mutable int m_cachedHeight = -1;
};

// The field of a command panel's form row: a value field and the note under
// it (mitcad#2688, GitHub mitcad/Mitcad#784). With a line edit set, it is
// never narrower, as a minimum, than what the line edit needs to show a
// sample value whole beside the buttons shown in it (the step buttons, fx,
// a field's mark), plus the form's spacing between a label and its field.
// A form that wraps long rows (QFormLayout::WrapLongRows) then puts the
// field under its label where the two do not fit side by side, rather than
// squeezing the value to a character or two beside the widest label: Qt
// tests a row's label column and its field's minimum against the form's
// width without that spacing, and gives the field the width less it. The
// minimum follows the buttons shown, the font and the style as they change.
// With a widest text set, a value the line edit holds that is wider than the
// sample counts instead, up to that widest text (mitcad#2759, GitHub
// mitcad/Mitcad#835: a signed limit such as -1234.56 mm beside Turn
// Roughing's label), so the form puts such a field under its label too
// rather than cutting its digits; a longer text (a formula) counts as the
// widest text, and the field's text scrolls as before.
// The line edit's placeholder counts whole (mitcad#7516: Manufacturing
// Check's "Auto (3 mm)" cut beside its label), whether it shows or a text
// stands over it, so that the field does not move as the first character is
// typed. While the user types, the minimum stays as it was (the field's mark
// that comes with a typed value and a wider value too) until the keyboard
// leaves the field or its text is set from elsewhere.
class ReadableFieldBox : public QWidget {
public:
  explicit ReadableFieldBox(QWidget* parent = nullptr);

  // The line edit, the text it shows whole and the form the box is a field
  // of (none: no spacing). A null line edit takes the minimum off. The
  // widest text, where given, is the widest of the line edit's own values
  // the minimum follows (none: only the sample counts). An empty sample
  // (a text field): only the placeholder counts.
  void setReadable(QLineEdit* edit, const QString& text, QFormLayout* form, const QString& widest = QString());
  QLineEdit* readableEdit() const { return m_edit; }
  // A field without a line edit (a selection's button and its ▸ and ✕,
  // mitcad#6089): its minimum is what it holds needs plus the spacing of
  // the form the box is a field of, so that the form puts it under its label
  // rather than giving it up to that spacing less than it needs.
  void setSpacingCounted(QFormLayout* form);
  // A widget on the line edit's line after it, `spacing` apart (a field's
  // preference link, mitcad#3246): its width counts in the minimum too,
  // while it is not hidden.
  void setBeside(QWidget* widget, int spacing);
  // The text the readable width is measured for: the sample, or the line
  // edit's own text where it is wider, up to the widest text.
  QString readableText() const;
  // The widest text as measured: each of its digits the line edit's font's
  // widest digit (the widest text itself without a line edit).
  QString widestText() const;
  // The line edit's readable width for that text and its placeholder, the
  // one before the typing while the user types (0 without a line edit,
  // while it is hidden or with neither).
  int readableWidth() const;

  QSize minimumSizeHint() const override;
  QSize sizeHint() const override;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  int formSpacing() const;
  // The user typed in the line edit: the minimum held; and let go.
  void holdWidth(const QString& typed);
  void releaseWidth();
  // The line edit's text changed: the minimum again where the text it is
  // measured for changed.
  void followText();

  QPointer<QLineEdit> m_edit;
  QString m_text;
  QString m_widest;
  QString m_measured;
  QPointer<QFormLayout> m_form;
  bool m_spacingCounted = false;
  QMetaObject::Connection m_textChanged;
  QMetaObject::Connection m_textEdited;
  mutable int m_laidOut = 0; // the readable width the form was last given
  int m_held = 0;            // that width while the user types, else 0
  QString m_typed;           // the text as last typed
  QPointer<QWidget> m_beside;
  int m_besideSpacing = 0;
};

} // namespace mitcad
