// SPDX-License-Identifier: MIT
#include "ParameterForm.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QAbstractButton>
#include <QApplication>
#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QFontMetrics>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPixmap>
#include <QRect>
#include <QRectF>
#include <QResizeEvent>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QSlider>
#include <QSpinBox>
#include <QStyle>
#include <QStyleOptionButton>
#include <QStyleOptionComboBox>
#include <QStyleOptionFocusRect>
#include <QStyleOptionFrame>
#include <QStyleOptionSlider>
#include <QStyleOptionSpinBox>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/ConfigurationsData.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Icons.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PanelIcons.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace forms {
namespace {

enum NoticeKind { kInformation, kWarning, kError };

// The spaces of the 4 px unit (docs/ui-conventions.md, Spacing).
constexpr int kRowSpacing = 8;
constexpr int kCompactSpacing = 4;
// A label column at most this wide; a longer label goes above its control
// (mitcad#2868: a narrow card), and in a narrow form the column is the one
// that keeps the most rows on their lines (updateLabelColumn). The compact
// form's for a narrow card.
constexpr int kLabelMost = 220;
constexpr int kCompactLabelMost = 120;
// A compact form at least this wide has the room of the full label column
// (mitcad#5869: a wide Docked card, 480 px of panel and about 410 to 440 px
// of form, stacked every row of the bin's options under the narrow card's
// 120 px); a narrower one (a Docked card of 256 to 300 px, the 262 px
// Floating card, the Configuration panel) keeps kCompactLabelMost. Where
// the wide card's whole labels and values do not fit on one line, their
// texts wrap at their words on it (mitcad#6341, updateLabelColumn).
constexpr int kCompactWide = 400;
// A narrow form's label column keeps to this share of its width where that
// leaves more rows on their lines than its whole most (updateLabelColumn);
// the owner's rows lined up with the form (mitcad#5567, one more group of
// its layout since mitcad#5731) count among those rows.
constexpr double kLabelShare = 0.45;
// Between a label above its control and the control (a stacked row).
constexpr int kStackSpacing = 2;
// The heading's folding arrow: a fixed square, so that a section's rows
// start under its icon and title at one indentation (sectionIndent).
constexpr int kToggleSide = 20;
constexpr int kHeadingSpacing = 4;

// Each at the size of the icons in `widget`: Icon size, on a tool card the
// panel's own (mitcad#7665, framework/PanelIcons.hpp).
int toggleSide(const QWidget* widget) { return iconSizeIn(widget, kToggleSide); }

// How far a section's rows and subsections are indented: under the
// heading's icon (or its title without one), past the arrow.
int sectionIndent(const QWidget* widget) { return toggleSide(widget) + kHeadingSpacing; }

// A control at the platform's normal size: QMacStyle otherwise picks the
// small or the mini size by the room a control gets, so that one form
// showed two sizes (mitcad#2691).
void normalSize(QWidget* widget) { widget->setAttribute(Qt::WA_MacNormalSize); }

// The least a control narrows to: the controls fill the controls' column,
// and their own minimum (a drop-down's longest choice, a spin box's widest
// number) must not make a narrow form (the Published card) wider than its
// card, which clipped the buttons' columns (mitcad#2691).
constexpr int kControlLeast = 64;

// The room of a rule warning's icon at a label's end: the icon (16) and
// its gap, counted in every label, so that a warning coming or going cuts
// no label and moves nothing.
int warningRoom(const QWidget* widget) { return iconSizeIn(widget, 16) + 4; }
// A slider's value field: room for a short value with its unit (less in
// the compact form); the slider beside it at least this wide, so that its
// handle has a way to go however narrow the form (mitcad#2691: in the
// Published card it had shrunk to its handle).
constexpr int kSliderFieldWidth = 90;
constexpr int kCompactSliderFieldWidth = 72;
constexpr int kSliderLeast = 96;
constexpr int kPictureColumns = 4;

// A slider's handle in its own coordinates, as its style draws it.
QRect sliderHandleRect(const QSlider* slider) {
  QStyleOptionSlider option;
  option.initFrom(slider);
  option.orientation = slider->orientation();
  option.minimum = slider->minimum();
  option.maximum = slider->maximum();
  option.sliderPosition = slider->sliderPosition();
  option.sliderValue = slider->value();
  option.upsideDown = slider->invertedAppearance();
  option.subControls = QStyle::SC_SliderGroove | QStyle::SC_SliderHandle;
  return slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, slider);
}

// The side of a row's small button: its 16 px icon and 2 px around it.
int rowButtonSide(const QWidget* widget) { return iconSizeIn(widget, 16) + 4; }

// A small flat button of a row (the help mark, the reset button): an icon
// of 16, nothing painted until hovered; its room kept while it is hidden,
// so that the controls of the rows line up and nothing moves.
QToolButton* rowButton(const QString& icon, const QString& name, QWidget* parent) {
  auto* button = new QToolButton(parent);
  button->setObjectName(name);
  button->setIcon(themeIcon(icon));
  button->setIconSize(iconSizeIn(parent, 16, 16));
  button->setAutoRaise(true);
  // The icon and 2 px around it, so that the row's 8 px spacing is the gap
  // the eye sees between the field, the reset button and the help mark.
  const int side = rowButtonSide(parent);
  button->setFixedSize(side, side);
  QSizePolicy policy = button->sizePolicy();
  policy.setRetainSizeWhenHidden(true);
  button->setSizePolicy(policy);
  return button;
}

// A picture of a choice: an image file (relative to the design's folder),
// else an icon of the app.
QIcon pictureIcon(const QString& picture, const QString& folder) {
  if (picture.isEmpty()) {
    return {};
  }
  const QFileInfo file(QDir(folder.isEmpty() ? QDir::currentPath() : folder), picture);
  if (file.isFile()) {
    const QPixmap pixmap(file.absoluteFilePath());
    if (!pixmap.isNull()) {
      return QIcon(pixmap);
    }
  }
  return themeIcon(picture);
}

QString compact(const QJsonObject& json) {
  return QString::fromUtf8(QJsonDocument(json).toJson(QJsonDocument::Compact));
}

// A field's label in the form's one label column: as wide as the column
// while there is room (sizeHint), narrower only when the form itself is
// (its text then wrapped at its words above the control, else elided); a
// rule's warning about the field as the
// warning's icon at its end, so that the column never changes for it.
class ColumnLabel : public QLabel {
public:
  explicit ColumnLabel(QWidget* parent) : QLabel(parent) {}

  void setColumn(int width) {
    if (width != m_column) {
      m_column = width;
      updateGeometry();
      update();
    }
  }
  int column() const { return m_column; }
  // The width the text needs, with the warning icon's room after it.
  int naturalWidth() const {
    return (text().isEmpty() ? 0 : fontMetrics().horizontalAdvance(text()) + 2) + warningRoom(this);
  }
  void setWarned(bool warned) {
    if (warned != m_warned) {
      m_warned = warned;
      update();
    }
  }
  bool warned() const { return m_warned; }
  // The field's value is not applied to the design yet (mitcad#6708): a dot
  // of the accent color where the warning's icon is, on that icon's corner
  // when both show.
  void setUnapplied(bool unapplied) {
    if (unapplied != m_unapplied) {
      m_unapplied = unapplied;
      update();
    }
  }
  // The tooltip (the help, a warning); an elided label (the last resort of
  // a narrow form, mitcad#2868) has its whole text first in it.
  void setTip(const QString& tip) {
    m_tip = tip;
    applyTip();
  }
  void setElided(bool elided) {
    if (elided != m_elided) {
      m_elided = elided;
      applyTip();
    }
  }
  bool elided() const { return m_elided; }
  // The text wrapped at its words (mitcad#6199: a label above its control
  // too long for its line, "Compartments across" beside the fx button and
  // the help mark of a Docked card): the height of its lines (0: on one
  // line), under `inset` that puts its first line on the center line of
  // the buttons beside it.
  void setWrapped(int height, int inset) {
    if (height != m_wrapHeight || inset != m_wrapInset) {
      m_wrapHeight = height;
      m_wrapInset = inset;
      updateGeometry();
      update();
    }
  }
  // The height of the text wrapped at its words in a label of `width` (the
  // room naturalWidth adds to the text off); 0 where one of its words is
  // wider than that.
  int wrappedHeight(int width) const {
    const int room = std::max(1, width - (naturalWidth() - fontMetrics().horizontalAdvance(text())));
    const QRect wrapped = fontMetrics().boundingRect(QRect(0, 0, room, 1 << 16), Qt::TextWordWrap, text());
    return wrapped.width() <= room ? wrapped.height() : 0;
  }

  QSize sizeHint() const override { return {m_column, linesHeight(QLabel::sizeHint().height())}; }
  QSize minimumSizeHint() const override {
    return {std::min(m_column, fontMetrics().horizontalAdvance(QStringLiteral("MMM"))),
            linesHeight(QLabel::minimumSizeHint().height())};
  }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    QRect area = contentsRect();
    // The icon's room is at the end whether it shows or not (warningRoom).
    const int side = iconSizeIn(this, 16);
    // On the first line of a wrapped text.
    const int middle =
        m_wrapHeight > 0 ? area.top() + m_wrapInset + fontMetrics().height() / 2 : area.center().y();
    const QRect mark(area.right() - side + 1, middle - side / 2, side, side);
    if (m_warned) {
      noticeIcon(NoticeLevel::Warning).paint(&painter, mark);
    }
    if (m_unapplied) {
      const qreal size = side / 2.0;
      const QRectF dot = m_warned ? QRectF(mark.right() + 1 - size, mark.top(), size, size)
                                  : QRectF(mark.left() + size / 2, mark.top() + size / 2, size, size);
      painter.save();
      painter.setRenderHint(QPainter::Antialiasing);
      // A ring of the background keeps it apart from the icon under it.
      painter.setPen(m_warned ? QPen(palette().color(backgroundRole()), 1.0) : QPen(Qt::NoPen));
      painter.setBrush(accentColor());
      painter.drawEllipse(dot);
      painter.restore();
    }
    area.setRight(mark.left() - 4);
    if (m_wrapHeight > 0) {
      area.setTop(area.top() + m_wrapInset);
      style()->drawItemText(&painter, area, Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, palette(), isEnabled(),
                            text(), foregroundRole());
      return;
    }
    const QString shown = fontMetrics().elidedText(text(), Qt::ElideRight, std::max(0, area.width()));
    style()->drawItemText(&painter, area, Qt::AlignLeft | Qt::AlignVCenter, palette(), isEnabled(), shown,
                          foregroundRole());
  }

private:
  // The label's height for its lines: `line` on one line.
  int linesHeight(int line) const { return m_wrapHeight > 0 ? std::max(line, m_wrapInset + m_wrapHeight) : line; }
  void applyTip() {
    if (!m_elided || text().isEmpty()) {
      setToolTip(m_tip);
      return;
    }
    setToolTip(m_tip.isEmpty() ? text() : QStringLiteral("%1\n%2").arg(text(), m_tip));
  }

  int m_column = 0;
  int m_wrapHeight = 0;
  int m_wrapInset = 0;
  bool m_warned = false;
  bool m_unapplied = false;
  bool m_elided = false;
  QString m_tip;
};

// A boolean's check box (mitcad#5610): its text never cut. Given less room
// than its text needs on one line (setRoom, the room its row gives it), the
// text wraps at its words under itself, as a command panel's long check box
// text does (docs/ui-conventions.md, Command panels), the box centred on the
// first line (Alignment); a click on the text toggles it as on one line.
class FormCheck : public QCheckBox {
public:
  using QCheckBox::QCheckBox;

  // The width with the text on one line.
  int lineWidth() const { return QCheckBox::sizeHint().width(); }
  // The least width that shows the text whole: the box and its longest
  // word, the text wrapped at the others.
  int wrappedWidth() const {
    int longest = 0;
    const QFontMetrics metrics = fontMetrics();
    for (const QString& word : text().split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
      longest = std::max(longest, metrics.horizontalAdvance(word));
    }
    return lineWidth() - textWidth() + longest;
  }
  // The height of the check box with its text on one line.
  int lineHeight() const { return QCheckBox::sizeHint().height(); }
  // The room the row gives it (0: as much as it asks for), and how far
  // under its top a wrapped text's first line starts, so that the line is
  // on the center line of the buttons beside it (mitcad#6341).
  void setRoom(int room, int inset = 0) {
    if (room != m_room || inset != m_inset) {
      m_room = room;
      m_inset = inset;
      updateGeometry();
      update();
    }
  }
  bool wrapped() const { return m_room > 0 && m_room < lineWidth(); }

  QSize sizeHint() const override {
    const QSize line = QCheckBox::sizeHint();
    if (!wrapped()) {
      return line;
    }
    return {m_room, m_inset + line.height() + std::max(0, wrappedTextHeight() - fontMetrics().height())};
  }
  QSize minimumSizeHint() const override { return wrapped() ? sizeHint() : QCheckBox::minimumSizeHint(); }

protected:
  bool hitButton(const QPoint& at) const override { return wrapped() ? rect().contains(at) : QCheckBox::hitButton(at); }

  void paintEvent(QPaintEvent* event) override {
    if (!wrapped()) {
      QCheckBox::paintEvent(event);
      return;
    }
    QPainter painter(this);
    QStyleOptionButton option;
    initStyleOption(&option);
    const QString shown = option.text;
    option.text.clear();
    // The box where the style puts it on a line of one line's height.
    const int line = QCheckBox::sizeHint().height();
    QStyleOptionButton box = option;
    box.rect.setTop(option.rect.top() + m_inset);
    box.rect.setHeight(std::min(line, option.rect.height()));
    box.rect = style()->subElementRect(QStyle::SE_CheckBoxIndicator, &box, this);
    style()->drawPrimitive(QStyle::PE_IndicatorCheckBox, &box, &painter, this);
    // The text from the first line's top, past the box.
    QRect area = style()->subElementRect(QStyle::SE_CheckBoxContents, &option, this);
    area.setTop(area.top() + m_inset + std::max(0, (line - fontMetrics().height()) / 2));
    style()->drawItemText(&painter, area, Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap | Qt::TextShowMnemonic,
                          option.palette, isEnabled(), shown, QPalette::WindowText);
    if ((option.state & QStyle::State_HasFocus) != 0) {
      QStyleOptionFocusRect focus;
      focus.initFrom(this);
      focus.rect = style()->itemTextRect(fontMetrics(), area, Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap,
                                         isEnabled(), shown);
      style()->drawPrimitive(QStyle::PE_FrameFocusRect, &focus, &painter, this);
    }
  }

private:
  // The text's width on one line, as the check box measures it.
  int textWidth() const { return fontMetrics().size(Qt::TextShowMnemonic, text()).width(); }
  // The text's height wrapped in the room past the box, where the style
  // puts the text (paintEvent).
  int wrappedTextHeight() const {
    QStyleOptionButton option;
    initStyleOption(&option);
    option.rect = QRect(0, 0, m_room, QCheckBox::sizeHint().height());
    const int room = std::max(1, style()->subElementRect(QStyle::SE_CheckBoxContents, &option, this).width());
    return fontMetrics()
        .boundingRect(QRect(0, 0, room, 1 << 16), Qt::TextWordWrap | Qt::TextShowMnemonic, text())
        .height();
  }

  int m_room = 0;
  int m_inset = 0;
};

// The width a line edit needs to show `shown` whole (as QLineEdit's own
// size hint measures, for that text instead of 17 x's), at least three
// digits' width.
int editWidth(const QLineEdit* edit, const QString& shown) {
  const QFontMetrics metrics = edit->fontMetrics();
  const QMargins textMargins = edit->textMargins();
  const QMargins contents = edit->contentsMargins();
  const int advance = std::max(metrics.horizontalAdvance(shown), metrics.horizontalAdvance(QStringLiteral("000")));
  // Qt's horizontal margin of 2 on each side and the cursor's room.
  const int inner = advance + 2 * 2 + 2 + textMargins.left() + textMargins.right() + contents.left() + contents.right();
  QStyleOptionFrame option;
  option.initFrom(edit);
  option.lineWidth = edit->hasFrame() ? edit->style()->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, edit) : 0;
  option.midLineWidth = 0;
  option.state |= QStyle::State_Sunken;
  option.features = QStyleOptionFrame::None;
  return edit->style()->sizeFromContents(QStyle::CT_LineEdit, &option, QSize(inner, metrics.height()), edit).width();
}

// The width a drop-down needs to show `shown` whole, with its arrow (and
// its icon's room when its items have icons).
int comboWidth(const QComboBox* combo, const QString& shown, bool icon) {
  const QFontMetrics metrics = combo->fontMetrics();
  int inner = metrics.horizontalAdvance(shown) + 4;
  if (icon) {
    inner += combo->iconSize().width() + 4;
  }
  QStyleOptionComboBox option;
  option.initFrom(combo);
  option.editable = combo->isEditable();
  option.frame = combo->hasFrame();
  option.currentText = shown;
  return combo->style()->sizeFromContents(QStyle::CT_ComboBox, &option, QSize(inner, metrics.height()), combo).width();
}

// The width a drop-down needs: its longest choice (`every`), else its
// current one.
int comboNeed(const QComboBox* combo, bool every) {
  bool icons = false;
  for (int i = 0; i < combo->count(); ++i) {
    icons = icons || !combo->itemIcon(i).isNull();
  }
  int most = comboWidth(combo, combo->currentText(), icons);
  if (every) {
    for (int i = 0; i < combo->count(); ++i) {
      most = std::max(most, comboWidth(combo, combo->itemText(i), icons));
    }
  }
  return most;
}

// The least width that shows a drop-down's longest choice (`every`), else
// its current one, whole where its style draws it (mitcad#6341): the text,
// 1 px in from each side of the style's room for it, and what the style
// keeps beside that room. comboNeed's size is the one the style asks for,
// with some px to spare, which a wide card's column has not.
int comboLeast(const QComboBox* combo, bool every) {
  const QFontMetrics metrics = combo->fontMetrics();
  int text = metrics.horizontalAdvance(combo->currentText());
  bool icons = false;
  for (int i = 0; i < combo->count(); ++i) {
    icons = icons || !combo->itemIcon(i).isNull();
    if (every) {
      text = std::max(text, metrics.horizontalAdvance(combo->itemText(i)));
    }
  }
  const int need = comboNeed(combo, every);
  QStyleOptionComboBox option;
  option.initFrom(combo);
  option.editable = combo->isEditable();
  option.frame = combo->hasFrame();
  option.rect = QRect(0, 0, need, combo->sizeHint().height());
  const QRect room = combo->style()->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, combo);
  const int least = text + 2 + (icons ? combo->iconSize().width() + 4 : 0) + (need - room.width());
  return room.isValid() ? std::min(need, least) : need;
}

// The least width a box layout gives `widget` (as Qt's layouts take it:
// its minimum width when one is set, else its minimum size hint, or its
// size hint where its policy does not let it shrink).
int leastWidth(const QWidget* widget) {
  if (widget == nullptr) {
    return 0;
  }
  const QSizePolicy::Policy policy = widget->sizePolicy().horizontalPolicy();
  int least = 0;
  if (policy != QSizePolicy::Ignored) {
    least = (policy & QSizePolicy::ShrinkFlag) != 0
                ? widget->minimumSizeHint().width()
                : std::max(widget->sizeHint().width(), widget->minimumSizeHint().width());
  }
  if (widget->minimumWidth() > 0) {
    least = widget->minimumWidth();
  }
  return std::min(least, widget->maximumWidth());
}

// The drop-down an owner's leading row holds: the control itself or one in
// it (Insert from Library's Version, in a holder it moves between places).
const QComboBox* comboIn(const QWidget* control) {
  if (control == nullptr) {
    return nullptr;
  }
  if (const auto* combo = qobject_cast<const QComboBox*>(control); combo != nullptr) {
    return combo;
  }
  return control->findChild<QComboBox*>();
}

// An integer's spin box whose arrows (and Up, Down, the wheel) send at
// once, as a step is a whole edit; typed digits wait for Enter or for the
// keyboard to leave.
class FormSpin : public QSpinBox {
public:
  using QSpinBox::QSpinBox;
  std::function<void()> stepped;

  void stepBy(int steps) override {
    QSpinBox::stepBy(steps);
    if (stepped) {
      stepped();
    }
  }
  // Something typed and not yet sent.
  bool typing() const { return lineEdit()->isModified(); }
  void sent() { lineEdit()->setModified(false); }
  // The width that shows the value whole, with the arrows (mitcad#2868;
  // as QAbstractSpinBox's size hint measures, for the value shown and the
  // range's ends where the range is a real one, not the open default).
  int wholeWidth() const {
    QStringList shown{text()};
    constexpr int kRealRange = 1000000;
    if (std::abs(minimum()) <= kRealRange) {
      shown << prefix() + textFromValue(minimum()) + suffix();
    }
    if (std::abs(maximum()) <= kRealRange) {
      shown << prefix() + textFromValue(maximum()) + suffix();
    }
    const QFontMetrics metrics = fontMetrics();
    int advance = 0;
    for (const QString& entry : std::as_const(shown)) {
      advance = std::max(advance, metrics.horizontalAdvance(entry + QLatin1Char(' ')));
    }
    QStyleOptionSpinBox option;
    initStyleOption(&option);
    const QSize inner(advance + 2, lineEdit()->sizeHint().height());
    return style()->sizeFromContents(QStyle::CT_SpinBox, &option, inner, this).width();
  }
};

} // namespace

// How a row is laid out (mitcad#2868, mitcad#5566): its label in the form's
// label column on its line (the label, the control, the row's buttons);
// its label above the line (Stacked); or its label and its buttons above
// the control, the control across the row's whole width (ButtonsAbove: a
// value that does not show whole even under its label beside the buttons).
enum class RowLayout { InLine, Stacked, ButtonsAbove };

// A row of the form (mitcad#2868): laid out as RowLayout says. The head
// line above the control's line is empty (and takes no room) while the
// row is in line.
class LabelledRow : public QWidget {
public:
  explicit LabelledRow(QWidget* parent) : QWidget(parent) {
    m_outer = new QVBoxLayout(this);
    m_outer->setContentsMargins(0, 0, 0, 0);
    m_outer->setSpacing(kStackSpacing);
    m_head = new QHBoxLayout();
    m_head->setContentsMargins(0, 0, 0, 0);
    m_head->setSpacing(kRowSpacing);
    m_outer->addLayout(m_head);
    // The buttons above the control, on one center line of their own, so
    // that they stay on a wrapped label's first line together.
    m_headButtons = new QHBoxLayout();
    m_headButtons->setContentsMargins(0, 0, 0, 0);
    m_headButtons->setSpacing(kRowSpacing);
    m_head->addLayout(m_headButtons);
    m_line = new QHBoxLayout();
    m_line->setContentsMargins(0, 0, 0, 0);
    m_line->setSpacing(kRowSpacing);
    m_outer->addLayout(m_line);
    m_label = new ColumnLabel(this);
    m_line->addWidget(m_label);
    // The control and the buttons after it on one center line of their own,
    // and the buttons on one of theirs, so that they stay on the first line
    // of a label or a check box's text wrapped beside them (mitcad#6341).
    m_beside = new QHBoxLayout();
    m_beside->setContentsMargins(0, 0, 0, 0);
    m_beside->setSpacing(kRowSpacing);
    m_line->addLayout(m_beside, 1);
    m_buttons = new QHBoxLayout();
    m_buttons->setContentsMargins(0, 0, 0, 0);
    m_buttons->setSpacing(kRowSpacing);
    m_beside->addLayout(m_buttons);
  }

  ColumnLabel* label() const { return m_label; }
  // The row's control (`second`: a slider's value field after it), before
  // the row's buttons.
  void addControl(QWidget* control, QWidget* second = nullptr) {
    m_beside->insertWidget(0, control, 1);
    if (second != nullptr) {
      m_beside->insertWidget(1, second);
    }
  }
  bool stacked() const { return m_layout != RowLayout::InLine; }
  RowLayout rowLayout() const { return m_layout; }
  // A button (or the room of the fields' buttons) after the control, at
  // the line's end; above the control with the label in ButtonsAbove.
  void addTrailing(QWidget* widget) {
    m_buttons->addWidget(widget);
    m_trailing << widget;
  }
  // Where the label sits on the line (a leading row's: at its top).
  void setLabelAlignment(Qt::Alignment alignment) {
    m_alignment = alignment;
    if (m_layout == RowLayout::InLine) {
      m_line->setAlignment(m_label, alignment);
    }
  }
  // Whether `trailing` (a widget of addTrailing) is ever shown on this row:
  // a field's reset button where it has a formula, its fx button where it
  // offers it, its help mark where it has help; never the room of the
  // fields' buttons kept after a leading row's control.
  virtual bool mayShow(const QWidget* /*trailing*/) const { return false; }
  // Whether the buttons this row never shows give their room to what is
  // beside them, where the form has its buttons above its controls
  // (ButtonsAbove): to the label on its line above the control
  // (mitcad#5610), and to a check box, which has no label above it and
  // keeps its buttons beside it (mitcad#6199: "Custom compartments" cut
  // beside the room of a reset button it never shows). The other controls
  // then end at the row's end, not before the buttons. In the other
  // layouts the buttons keep their room, so that every control ends at one
  // x.
  bool givesButtonRoom() const { return m_givesRoom; }
  // The room the buttons give (givesButtonRoom): those at the line's side of
  // the label or the check box that this row never shows, each with the
  // spacing before it, up to the first one it may show, so that the
  // buttons it shows stay where the other rows have them.
  int givenButtonRoom() const {
    if (!givesButtonRoom()) {
      return 0;
    }
    int room = 0;
    for (const QWidget* widget : std::as_const(m_trailing)) {
      if (mayShow(widget)) {
        break;
      }
      room += kRowSpacing + forms::leastWidth(widget);
    }
    return room;
  }
  // The label (and the buttons) where `layout` puts them; a row without a
  // label's text (a check box's) has no head line: stacked, its label
  // column is only left out.
  void setRowLayout(RowLayout layout) {
    m_givesRoom = layout == RowLayout::ButtonsAbove;
    if (layout == RowLayout::ButtonsAbove && m_label->text().isEmpty()) {
      layout = RowLayout::Stacked;
    }
    if (layout == m_layout) {
      giveButtonRoom();
      return;
    }
    m_layout = layout;
    m_head->removeWidget(m_label);
    m_line->removeWidget(m_label);
    for (QWidget* widget : std::as_const(m_trailing)) {
      m_headButtons->removeWidget(widget);
      m_buttons->removeWidget(widget);
    }
    switch (layout) {
    case RowLayout::InLine:
      m_line->insertWidget(0, m_label, 0, m_alignment);
      break;
    case RowLayout::Stacked:
      m_head->insertWidget(0, m_label);
      break;
    case RowLayout::ButtonsAbove:
      m_head->insertWidget(0, m_label, 1);
      break;
    }
    QHBoxLayout* buttons = layout == RowLayout::ButtonsAbove ? m_headButtons : m_buttons;
    for (QWidget* widget : std::as_const(m_trailing)) {
      buttons->addWidget(widget);
    }
    m_label->setVisible(layout == RowLayout::InLine || !m_label->text().isEmpty());
    giveButtonRoom();
  }
  // The label wrapped at its words, `height` high (0: on one line): what is
  // on its line (the buttons above the control; the control and its buttons
  // where the label is beside it, mitcad#6341) stands on its first line's
  // center (docs/ui-reference/alignment.md), whichever of the two is higher.
  void wrapLabel(int height) {
    int inset = 0;
    if (height > 0 && m_layout != RowLayout::Stacked) {
      // A leading row's control may have several lines: its label is as
      // high as the first (setLabelAlignment).
      const int line = m_layout == RowLayout::ButtonsAbove ? m_headButtons->sizeHint().height()
                       : m_alignment != Qt::Alignment()    ? m_label->minimumHeight()
                                                           : m_beside->sizeHint().height();
      inset = std::max(0, (line - m_label->fontMetrics().height()) / 2);
    }
    m_label->setWrapped(height, inset);
    const Qt::Alignment alignment = height > 0 ? Qt::AlignTop : Qt::Alignment();
    if (m_headButtons->alignment() != alignment) {
      m_head->setAlignment(m_headButtons, alignment);
    }
    const Qt::Alignment beside = m_layout == RowLayout::InLine ? alignment : Qt::Alignment();
    if (m_beside->alignment() != beside) {
      m_line->setAlignment(m_beside, beside);
    }
  }
  // The buttons beside a check box whose text wraps on the row's line
  // (mitcad#6341) at the row's top, else on the row's center line; how far
  // under the top the text's first line, `line` high, starts to share their
  // center line.
  int buttonsOnFirstLine(bool wrapped, int line) {
    const Qt::Alignment alignment = wrapped ? Qt::AlignTop : Qt::Alignment();
    if (m_buttons->alignment() != alignment) {
      m_beside->setAlignment(m_buttons, alignment);
    }
    return wrapped ? std::max(0, (m_buttons->sizeHint().height() - line) / 2) : 0;
  }

protected:
  // A trailing widget kept out of the line (`given`: its room given to the
  // label or the check box beside it) or back in it: the room of the
  // fields' buttons after a leading row's control is hidden; a button
  // keeps its own visibility and only stops keeping its room while hidden.
  virtual void setRoomGiven(QWidget* widget, bool given) { widget->setVisible(!given); }

private:
  // The room of the buttons this row never shows given to the label or the
  // check box beside them (givenButtonRoom), or kept again.
  void giveButtonRoom() {
    bool giving = givesButtonRoom();
    for (QWidget* widget : std::as_const(m_trailing)) {
      giving = giving && !mayShow(widget);
      setRoomGiven(widget, giving);
    }
  }

  QVBoxLayout* m_outer = nullptr;
  QHBoxLayout* m_head = nullptr; // the label (and the buttons) above the line
  QHBoxLayout* m_headButtons = nullptr; // the buttons in m_head (ButtonsAbove)
  QHBoxLayout* m_line = nullptr; // the label (in line) and m_beside
  QHBoxLayout* m_beside = nullptr; // the control and m_buttons
  QHBoxLayout* m_buttons = nullptr; // the buttons beside the control
  ColumnLabel* m_label = nullptr;
  QList<QWidget*> m_trailing;
  Qt::Alignment m_alignment;
  RowLayout m_layout = RowLayout::InLine;
  bool m_givesRoom = false;
};

// One field of the form, from the left: its label (in the form's label
// column), its control, the reset button, the fx button of a bindable form
// and the help mark, on one center line (docs/ui-conventions.md, "A
// parameter form"). The buttons keep their room while hidden, so that the
// controls of every row end at one x.
class FieldRow : public LabelledRow {
public:
  FieldRow(ParameterForm* form, const Field& field, int depth, QWidget* parent)
      : LabelledRow(parent), m_form(form), m_field(field), m_depth(depth) {
    setObjectName(QStringLiteral("parameterFormRow_%1").arg(field.name));
    setContextMenuPolicy(Qt::CustomContextMenu);
    connect(this, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) {
      emit m_form->fieldMenuRequested(m_field.name, mapToGlobal(at));
    });
    m_label = label();
    m_label->setObjectName(QStringLiteral("parameterFormLabel_%1").arg(field.name));
    build();
    for (QWidget* control : controls()) {
      normalSize(control);
    }
    // (A slider's value field keeps its width, the pictures and a check
    // box their own.)
    if (m_control != nullptr && m_control != m_check && m_slider == nullptr && m_pictures == nullptr) {
      m_control->setMinimumWidth(uiRoomSize(kControlLeast));
    }
    m_reset = rowButton(QStringLiteral("reset-formula"), QStringLiteral("parameterFormReset_%1").arg(field.name), this);
    m_reset->setFocusPolicy(Qt::TabFocus);
    m_reset->setAccessibleName(ParameterForm::tr("Reset %1 to its formula").arg(field.shownLabel()));
    connect(m_reset, &QToolButton::clicked, this, [this] {
      qDebug().noquote() << QStringLiteral("%1 reset: %2").arg(m_form->m_logName, m_field.name);
      m_form->send(resetCommand(m_field.name));
    });
    addTrailing(m_reset);
    if (m_form->m_bindable) {
      // The fx affordance: on every row of such a form, shown on those that
      // offer it, so that the controls line up.
      m_fx = fxButton(this);
      m_fx->setObjectName(QStringLiteral("parameterFormBind_%1").arg(field.name));
      m_fx->setCheckable(true);
      m_fx->setFocusPolicy(Qt::TabFocus);
      QSizePolicy policy = m_fx->sizePolicy();
      policy.setRetainSizeWhenHidden(true);
      m_fx->setSizePolicy(policy);
      m_fx->setAccessibleName(ParameterForm::tr("Bind %1 to a formula").arg(field.shownLabel()));
      connect(m_fx, &QToolButton::clicked, this, [this] {
        if (m_field.binding.isEmpty()) {
          m_form->startBinding(m_field.name);
        } else {
          m_form->edited(m_field.name, QString());
        }
      });
      addTrailing(m_fx);
    }
    m_help = rowButton(QStringLiteral("help-mark"), QStringLiteral("parameterFormHelp_%1").arg(field.name), this);
    m_help->setFocusPolicy(Qt::NoFocus);
    m_help->setAccessibleName(ParameterForm::tr("Help on %1").arg(field.shownLabel()));
    connect(m_help, &QToolButton::clicked, this, [this] {
      // The help where touch and the keyboard reach it too, not only the
      // pointer resting on the mark.
      QToolTip::showText(m_help->mapToGlobal(QPoint(0, m_help->height())), m_field.help, m_help);
    });
    addTrailing(m_help);
    // The texts that do not change with the value.
    const bool box = field.control() == Control::CheckBox;
    m_label->setText(box ? QString() : field.shownLabel());
    m_help->setToolTip(field.help);
    m_help->setVisible(!field.help.isEmpty());
  }

  int depth() const { return m_depth; }
  void setDepth(int depth) { m_depth = depth; }
  QString shape() const { return m_field.shape(); }
  const Field& field() const { return m_field; }
  QWidget* control() const { return m_control; }
  // The control's width that shows its value whole (mitcad#2868): a
  // field's text, a spin box's number and arrows, a drop-down's longest
  // choice (`every`) or its current one, a slider with its value's field,
  // a check box with its text.
  int wholeWidth(bool every) const {
    if (!m_field.binding.isEmpty()) {
      return m_edit != nullptr ? editWidth(m_edit, m_edit->text()) : 0;
    }
    switch (m_field.control()) {
    case Control::Number:
    case Control::Text:
      return m_edit != nullptr ? editWidth(m_edit, m_edit->text()) : 0;
    case Control::Spin:
      return m_spin != nullptr ? m_spin->wholeWidth() : 0;
    case Control::Slider:
      return uiRoomSize(kSliderLeast) + kRowSpacing +
             (m_form->m_compact ? kCompactSliderFieldWidth : kSliderFieldWidth);
    case Control::CheckBox:
      return m_check != nullptr ? m_check->lineWidth() : 0;
    case Control::DropDown:
      return m_combo != nullptr ? comboNeed(m_combo, every) : 0;
    case Control::Pictures:
      return m_control != nullptr ? m_control->minimumSizeHint().width() : 0;
    }
    return 0;
  }
  // The least width that shows the value whole where its text may wrap
  // (mitcad#5610: a check box's text wraps at its words under itself);
  // `whole` for any other control (its wholeWidth and leastWidth).
  int wrappedWidth(int whole) const {
    return m_check != nullptr && m_field.binding.isEmpty() ? m_check->wrappedWidth() : whole;
  }
  // The least width the row's line gives its control (mitcad#5566: a spin
  // box's 64 px, wider than its number, took the room from its label,
  // which showed "W…" while the spin box and its buttons kept a gap).
  int leastWidth() const {
    if (m_slider != nullptr && m_field.binding.isEmpty()) {
      return forms::leastWidth(m_slider) + kRowSpacing + forms::leastWidth(m_edit);
    }
    if (m_check != nullptr && m_field.binding.isEmpty()) {
      return m_check->lineWidth();
    }
    return m_control != nullptr ? forms::leastWidth(m_control) : 0;
  }
  FormCheck* check() const { return m_field.binding.isEmpty() ? m_check : nullptr; }
  // The buttons this row may show (LabelledRow::mayShow): the reset button
  // of a value with a formula it may override, the fx button where the form
  // offers it for the field, the help mark of a field with help.
  bool mayShow(const QWidget* trailing) const override {
    if (trailing == m_reset) {
      return !m_field.formula.isEmpty() && !m_field.driven;
    }
    if (trailing == m_fx) {
      return m_field.bindable;
    }
    if (trailing == m_help) {
      return !m_field.help.isEmpty();
    }
    return true;
  }
  QToolButton* reset() const { return m_reset; }
  QToolButton* help() const { return m_help; }
  QToolButton* fx() const { return m_fx; }
  QSlider* slider() const { return m_slider; }
  QLineEdit* bindingField() const { return m_field.binding.isEmpty() ? nullptr : m_edit; }
  // What is typed in the row's field or spin box and not sent yet
  // (ParameterForm::typing, commitTyped, dropTyped); none of a binding's.
  bool typing() const {
    return m_field.binding.isEmpty() &&
           ((m_edit != nullptr && !m_edit->isReadOnly() && m_edit->isModified()) ||
            (m_spin != nullptr && !m_spin->isReadOnly() && m_spin->typing()));
  }
  void commitTyped() {
    if (!typing()) {
      return;
    }
    if (m_spin != nullptr) {
      m_spin->interpretText();
      commitSpin();
    } else {
      commitText();
    }
  }
  void dropTyped() {
    if (typing()) {
      if (m_spin != nullptr) {
        m_spin->sent();
      } else {
        m_edit->setModified(false);
      }
    }
  }

  // The field's value, visibility and reset button as the form has them now.
  void setField(const Field& field) {
    m_field = field;
    m_updating = true;
    if (m_fx != nullptr) {
      const QSignalBlocker blocker(m_fx);
      m_fx->setChecked(!field.binding.isEmpty());
      m_fx->setVisible(field.bindable);
      m_fx->setToolTip(field.binding.isEmpty() ? ParameterForm::tr("Bind to a formula")
                                               : ParameterForm::tr("Bound to %1").arg(field.binding));
    }
    m_sentBinding.clear();
    updateTips();
    if (!field.binding.isEmpty()) {
      showText(m_edit, field.binding);
      m_updating = false;
      m_reset->setVisible(false);
      setVisible(field.visible);
      return;
    }
    switch (field.control()) {
    case Control::Number:
    case Control::Text:
      showText(m_edit, field.text);
      break;
    case Control::Spin:
      if (m_spin != nullptr && !(m_spin->hasFocus() && m_spin->typing())) {
        const QSignalBlocker blocker(m_spin);
        m_spin->setValue(static_cast<int>(std::lround(field.number())));
        m_spin->sent();
      }
      break;
    case Control::Slider:
      if (m_slider != nullptr && m_scale && !m_slider->isSliderDown()) {
        const QSignalBlocker blocker(m_slider);
        m_slider->setValue(sliderPosition(*m_scale, field.number()));
      }
      if (m_slider == nullptr || !m_slider->isSliderDown()) {
        showText(m_edit, field.text);
      }
      break;
    case Control::CheckBox:
      if (m_check != nullptr) {
        const QSignalBlocker blocker(m_check);
        m_check->setChecked(field.checked());
      }
      break;
    case Control::DropDown:
      if (m_combo != nullptr) {
        const QSignalBlocker blocker(m_combo);
        m_combo->setCurrentIndex(field.choiceIndex());
      }
      break;
    case Control::Pictures:
      if (m_pictures != nullptr) {
        // Not exclusive while it is set: a value of no choice checks none.
        const int index = field.choiceIndex();
        m_pictures->setExclusive(false);
        for (QAbstractButton* button : m_pictures->buttons()) {
          const QSignalBlocker blocker(button);
          button->setChecked(m_pictures->id(button) == index);
        }
        m_pictures->setExclusive(true);
      }
      break;
    }
    m_updating = false;
    const bool resettable = field.overridden && !field.formula.isEmpty() && !field.driven;
    m_reset->setToolTip(ParameterForm::tr("Back to the formula: %1").arg(field.formula));
    m_reset->setVisible(resettable);
    setVisible(field.visible);
  }

protected:
  // A button keeps its room while hidden, but where it gives it (it is
  // never shown on this row): its visibility stays the field's.
  void setRoomGiven(QWidget* widget, bool given) override {
    QSizePolicy policy = widget->sizePolicy();
    if (policy.retainSizeWhenHidden() == given) {
      policy.setRetainSizeWhenHidden(!given);
      widget->setSizePolicy(policy);
    }
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_slider && m_slider != nullptr) {
      const QEvent::Type type = event->type();
      if ((type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick) && !m_sliderPressed) {
        // The value and where the press is, before the slider takes it.
        m_sliderPressed = true;
        m_sliderDragged = false;
        m_pressValue = m_slider->value();
        m_pressOnHandle =
            sliderHandleRect(m_slider).contains(static_cast<QMouseEvent*>(event)->position().toPoint());
      } else if (type == QEvent::MouseButtonRelease && m_sliderPressed) {
        m_sliderPressed = false;
        // A click on the handle without a drag changes nothing: the value
        // the style set at the press goes back, unsent.
        if (m_pressOnHandle && !m_sliderDragged && m_pressValue && m_slider->value() != *m_pressValue) {
          const QSignalBlocker blocker(m_slider);
          m_slider->setValue(*m_pressValue);
        }
        // A click on the groove (no drag): its value now. A drag's comes
        // with sliderReleased, once the slider has taken this release;
        // either only when it differs from the value at the press.
        if (!m_slider->isSliderDown()) {
          sendSliderPosition();
        }
      }
      return QWidget::eventFilter(watched, event);
    }
    if (event->type() != QEvent::KeyPress || (watched != m_edit && watched != m_spin)) {
      return QWidget::eventFilter(watched, event);
    }
    const int key = static_cast<QKeyEvent*>(event)->key();
    if (!m_field.binding.isEmpty() && watched == m_edit) {
      // A binding's field: Esc puts its expression back (a binding just
      // started goes), Enter takes it.
      if (key == Qt::Key_Escape) {
        m_edit->setText(m_field.binding);
        m_edit->setModified(false);
        if (m_form->m_starting == m_field.name) {
          m_form->cancelBinding();
        }
        return true;
      }
      if (key == Qt::Key_Return || key == Qt::Key_Enter) {
        commitBinding(false);
        return true;
      }
      return QWidget::eventFilter(watched, event);
    }
    // Esc in a field puts the value back.
    if (watched == m_edit && key == Qt::Key_Escape && m_edit->isModified()) {
      m_edit->setText(m_field.text);
      m_edit->setModified(false);
      qDebug().noquote() << QStringLiteral("%1 restored: %2 = %3").arg(m_form->m_logName, m_field.name, m_field.text);
      return true;
    }
    // Enter sends the value and stays in the field: it is not the
    // window's default button (OK, on macOS).
    if (key == Qt::Key_Return || key == Qt::Key_Enter) {
      if (watched == m_spin) {
        m_spin->interpretText();
        commitSpin();
      } else {
        commitText();
      }
      return true;
    }
    return QWidget::eventFilter(watched, event);
  }

private:
  // The tooltips: the help, a binding or a formula on the control, and the
  // rule warnings about the field on its label and its control, with the
  // warning's icon at the label's end (docs/ui-conventions.md, "A
  // parameter form").
  void updateTips() {
    QStringList warnings;
    for (const QString& message : std::as_const(m_field.warnings)) {
      warnings << sentence(message);
    }
    const QString warned =
        warnings.isEmpty() ? QString() : noticeLevelText(NoticeLevel::Warning, warnings.join(QLatin1Char(' ')));
    m_label->setWarned(!warnings.isEmpty());
    m_label->setUnapplied(m_field.unapplied);
    QStringList first;
    if (m_field.unapplied) {
      first << ParameterForm::tr("Not applied: the design has %1").arg(m_field.applied);
    }
    if (!warned.isEmpty()) {
      first << warned;
    }
    const auto joined = [&first](const QString& tip) {
      return (tip.isEmpty() ? first : first + QStringList{tip}).join(QLatin1Char('\n'));
    };
    m_label->setTip(joined(m_field.help));
    QString tip = m_field.help;
    if (!m_field.binding.isEmpty()) {
      tip = ParameterForm::tr("Bound to a formula");
    } else if (m_field.driven) {
      tip = ParameterForm::tr("By formula: %1").arg(m_field.expression);
    }
    for (QWidget* control : controls()) {
      // A slider without help says its range.
      const bool range = control == m_slider && tip.isEmpty() && !m_field.minText.isEmpty() &&
                         !m_field.maxText.isEmpty();
      control->setToolTip(
          joined(range ? ParameterForm::tr("%1 to %2").arg(m_field.minText, m_field.maxText) : tip));
      control->setAccessibleDescription(first.join(QLatin1Char('\n')));
    }
  }

  QList<QWidget*> controls() const {
    QList<QWidget*> out;
    for (QWidget* widget : {static_cast<QWidget*>(m_edit), static_cast<QWidget*>(m_spin),
                            static_cast<QWidget*>(m_slider), static_cast<QWidget*>(m_check),
                            static_cast<QWidget*>(m_combo)}) {
      if (widget != nullptr) {
        out << widget;
      }
    }
    if (m_pictures != nullptr) {
      for (QAbstractButton* button : m_pictures->buttons()) {
        out << button;
      }
    }
    return out;
  }

  // A field's text unless something is typed in it that was not sent.
  void showText(QLineEdit* edit, const QString& text) {
    if (edit == nullptr || (edit->hasFocus() && edit->isModified())) {
      return;
    }
    if (edit->text() != text) {
      edit->setText(text);
      edit->setCursorPosition(0);
    }
    edit->setModified(false);
  }

  QLineEdit* makeField(const QString& name) {
    auto* edit = new QLineEdit(this);
    edit->setObjectName(name);
    edit->setReadOnly(m_field.driven);
    edit->installEventFilter(this);
    edit->setAccessibleName(m_field.shownLabel());
    connect(edit, &QLineEdit::editingFinished, this, [this] { commitText(); });
    connect(edit, &QLineEdit::textEdited, m_form, &ParameterForm::typed);
    return edit;
  }

  // What is typed in the field, sent once when it differs from the value.
  void commitText() {
    if (m_updating || m_edit == nullptr || m_edit->isReadOnly() || !m_edit->isModified()) {
      return;
    }
    m_edit->setModified(false);
    const QString typed = m_edit->text().trimmed();
    if (typed == m_field.text.trimmed() || typed == m_field.expression.trimmed()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("%1 typed: %2 = %3").arg(m_form->m_logName, m_field.name, typed);
    m_form->send(configureCommand(m_field.name, typedValue(m_field, typed)));
  }

  // The spin box's value, sent when it differs from the value.
  void commitSpin() {
    if (m_updating || m_spin == nullptr || m_spin->isReadOnly()) {
      return;
    }
    m_spin->sent();
    const int value = m_spin->value();
    if (value == static_cast<int>(std::lround(m_field.number()))) {
      return;
    }
    m_form->send(configureCommand(m_field.name, value));
  }

  // The slider's value, sent when it differs from the value and no mouse
  // button holds the slider (a drag or a press sends on its release).
  void sendSliderPosition() {
    if (m_updating || m_slider == nullptr || !m_scale || m_slider->isSliderDown() || m_sliderPressed) {
      return;
    }
    m_form->m_loggedHandle.clear();
    const int position = m_slider->value();
    const std::optional<int> pressed = std::exchange(m_pressValue, std::nullopt);
    if ((pressed && position == *pressed) || position == sliderPosition(*m_scale, m_field.number())) {
      return;
    }
    m_form->send(configureCommand(m_field.name, sliderValue(m_field, *m_scale, position)));
  }

  // A binding's field typed in: the new expression (empty unbinds); left as
  // it was, a binding just started goes when the keyboard leaves it.
  void commitBinding(bool leaving) {
    if (m_updating || m_edit == nullptr) {
      return;
    }
    const QString typed = m_edit->text().trimmed();
    m_edit->setModified(false);
    if (typed == m_sentBinding) {
      return; // given already, the form not yet again
    }
    if (typed == m_field.binding.trimmed()) {
      if (leaving && m_form->m_starting == m_field.name) {
        m_form->cancelBinding();
      }
      return;
    }
    m_sentBinding = typed;
    m_form->edited(m_field.name, typed);
  }

  void build() {
    const QString name = QStringLiteral("parameterFormField_%1").arg(m_field.name);
    if (!m_field.binding.isEmpty()) {
      // The expression in the bound style (docs/ui-conventions.md, the
      // color roles: one fx style), typed in as a field.
      m_edit = new QLineEdit(this);
      m_edit->setObjectName(name);
      m_edit->setAccessibleName(m_field.shownLabel());
      m_edit->installEventFilter(this);
      setRoleStyleSheet(m_edit,
                        ColorRole::BoundText,
                        QStringLiteral("QLineEdit { color: %1; background: %2; border-radius: 6px; padding: 2px 4px; }"),
                        ColorRole::BoundFill);
      m_edit->setText(m_field.binding);
      connect(m_edit, &QLineEdit::editingFinished, this, [this] { commitBinding(true); });
      m_control = m_edit;
      addControl(m_edit);
      if (m_form->m_bindingEditor) {
        m_form->m_bindingEditor(m_edit, m_field);
      }
      return;
    }
    switch (m_field.control()) {
    case Control::Number:
    case Control::Text:
      m_edit = makeField(name);
      m_control = m_edit;
      addControl(m_edit);
      break;
    case Control::Spin: {
      m_spin = new FormSpin(this);
      m_spin->setObjectName(name);
      m_spin->setAccessibleName(m_field.shownLabel());
      const int step = std::max(1, static_cast<int>(std::lround(m_field.step.value_or(1.0))));
      m_spin->setRange(m_field.min ? static_cast<int>(std::ceil(*m_field.min - 1e-9)) : -1000000000,
                       m_field.max ? static_cast<int>(std::floor(*m_field.max + 1e-9)) : 1000000000);
      m_spin->setSingleStep(step);
      m_spin->setKeyboardTracking(false);
      m_spin->setReadOnly(m_field.driven);
      m_spin->setButtonSymbols(m_field.driven ? QAbstractSpinBox::NoButtons : QAbstractSpinBox::UpDownArrows);
      m_spin->installEventFilter(this);
      m_spin->stepped = [this] { commitSpin(); };
      connect(m_spin, &QSpinBox::editingFinished, this, [this] { commitSpin(); });
      connect(m_spin->findChild<QLineEdit*>(), &QLineEdit::textEdited, m_form, &ParameterForm::typed);
      m_control = m_spin;
      addControl(m_spin);
      break;
    }
    case Control::Slider: {
      m_scale = sliderScale(m_field);
      m_slider = new QSlider(Qt::Horizontal, this);
      m_slider->setObjectName(QStringLiteral("parameterFormSlider_%1").arg(m_field.name));
      m_slider->setAccessibleName(m_field.shownLabel());
      m_slider->setRange(0, m_scale ? m_scale->positions : 0);
      m_slider->setEnabled(!m_field.driven);
      m_edit = makeField(name);
      m_edit->setFixedWidth(m_form->m_compact ? kCompactSliderFieldWidth : kSliderFieldWidth);
      m_slider->setMinimumWidth(uiRoomSize(kSliderLeast));
      // While the handle is dragged the field shows the value at it.
      connect(m_slider, &QSlider::sliderMoved, this, [this](int position) {
        m_sliderDragged = m_sliderDragged || m_sliderPressed;
        if (m_scale) {
          const QJsonValue value = sliderValue(m_field, *m_scale, position);
          m_edit->setText(value.isString() ? value.toString() : numberText(value.toDouble()));
          const QString line = QStringLiteral("%1 %2 at the handle: %3").arg(m_form->m_logName, m_field.name, m_edit->text());
          if (line != m_form->m_loggedHandle) {
            m_form->m_loggedHandle = line;
            qDebug().noquote() << line;
          }
        }
      });
      // On release, and for a key at once. A press can move the value
      // before the handle is down (a style that sets the value where the
      // left button presses, the Windows 11 one, to the pixel's rounding
      // even on the handle's centre): the mouse's changes wait for its
      // release (eventFilter), so that a drag sets one value, one undo step.
      m_slider->installEventFilter(this);
      connect(m_slider, &QSlider::sliderReleased, this, [this] { sendSliderPosition(); });
      connect(m_slider, &QSlider::valueChanged, this, [this] { sendSliderPosition(); });
      m_control = m_edit;
      addControl(m_slider, m_edit);
      break;
    }
    case Control::CheckBox:
      m_check = new FormCheck(m_field.shownLabel(), this);
      m_check->setObjectName(name);
      m_check->setEnabled(!m_field.driven);
      connect(m_check, &QCheckBox::clicked, this, [this](bool on) {
        if (m_updating || on == m_field.checked()) {
          return;
        }
        m_form->send(configureCommand(m_field.name, on));
      });
      m_control = m_check;
      addControl(m_check);
      break;
    case Control::DropDown:
      m_combo = new QComboBox(this);
      m_combo->setObjectName(name);
      // As wide as the controls' column, not as its longest choice.
      m_combo->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
      m_combo->setMinimumContentsLength(6);
      m_combo->setAccessibleName(m_field.shownLabel());
      for (const Choice& choice : std::as_const(m_field.choices)) {
        m_combo->addItem(pictureIcon(choice.picture, m_form->m_pictureFolder), choice.shown());
      }
      m_combo->setEnabled(!m_field.driven);
      connect(m_combo, &QComboBox::activated, this, [this](int index) {
        if (m_updating || index < 0 || index >= m_field.choices.size() || index == m_field.choiceIndex()) {
          return;
        }
        m_form->send(configureCommand(m_field.name, m_field.choices.at(index).value));
      });
      m_control = m_combo;
      addControl(m_combo);
      break;
    case Control::Pictures: {
      auto* grid = new QWidget(this);
      grid->setObjectName(name);
      auto* gridLayout = new QGridLayout(grid);
      gridLayout->setContentsMargins(0, 0, 0, 0);
      gridLayout->setSpacing(4);
      m_pictures = new QButtonGroup(this);
      m_pictures->setExclusive(true);
      for (int i = 0; i < m_field.choices.size(); ++i) {
        const Choice& choice = m_field.choices.at(i);
        auto* button = new QToolButton(grid);
        button->setObjectName(QStringLiteral("parameterFormPicture_%1_%2").arg(m_field.name).arg(i));
        button->setCheckable(true);
        button->setAutoRaise(true);
        button->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        button->setIcon(pictureIcon(choice.picture, m_form->m_pictureFolder));
        button->setIconSize(uiIconSize(48, 48));
        button->setText(choice.shown());
        button->setAccessibleName(QStringLiteral("%1: %2").arg(m_field.shownLabel(), choice.shown()));
        button->setEnabled(!m_field.driven);
        m_pictures->addButton(button, i);
        gridLayout->addWidget(button, i / kPictureColumns, i % kPictureColumns);
      }
      // The pictures at the left of the controls' column.
      gridLayout->setColumnStretch(kPictureColumns, 1);
      connect(m_pictures, &QButtonGroup::idClicked, this, [this](int index) {
        if (m_updating || index < 0 || index >= m_field.choices.size() || index == m_field.choiceIndex()) {
          return;
        }
        m_form->send(configureCommand(m_field.name, m_field.choices.at(index).value));
      });
      m_control = grid;
      addControl(grid);
      break;
    }
    }
  }

  ParameterForm* m_form;
  Field m_field;
  int m_depth = 0; // 0 for a field of no group, 1 in a section, 2 in a subsection
  ColumnLabel* m_label = nullptr; // LabelledRow's
  QWidget* m_control = nullptr;
  QLineEdit* m_edit = nullptr;
  FormSpin* m_spin = nullptr;
  QSlider* m_slider = nullptr;
  FormCheck* m_check = nullptr;
  QComboBox* m_combo = nullptr;
  QButtonGroup* m_pictures = nullptr;
  QToolButton* m_help = nullptr;
  QToolButton* m_reset = nullptr;
  QToolButton* m_fx = nullptr;
  QString m_sentBinding; // a binding's expression given, until the form comes again
  std::optional<SliderScale> m_scale;
  bool m_updating = false;
  bool m_sliderPressed = false; // a mouse button pressed on the slider, until its release
  bool m_sliderDragged = false; // the handle moved by that press's drag
  bool m_pressOnHandle = false; // that press on the handle, not the groove
  std::optional<int> m_pressValue; // the slider's value at that press, until its release is sent
};

// A parameter group's section: a flat heading (its folding arrow, its icon,
// its label), its help under it, and its fields and subsections.
class SectionBox : public QWidget {
public:
  SectionBox(ParameterForm* form, const QString& group, QWidget* parent) : QWidget(parent), m_form(form), m_group(group) {
    setObjectName(QStringLiteral("parameterFormSection_%1").arg(group));
    auto* layout = new QVBoxLayout(this);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(4);
    m_heading = new QWidget(this);
    m_heading->setObjectName(QStringLiteral("parameterFormHeading_%1").arg(group));
    m_heading->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(m_heading, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) {
      emit m_form->sectionMenuRequested(m_group, m_heading->mapToGlobal(at));
    });
    auto* row = new QHBoxLayout(m_heading);
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(kHeadingSpacing);
    m_toggle = new QToolButton(m_heading);
    m_toggle->setObjectName(QStringLiteral("parameterFormSectionToggle_%1").arg(group));
    m_toggle->setAutoRaise(true);
    m_toggle->setFixedSize(toggleSide(this), toggleSide(this));
    m_toggle->setFocusPolicy(Qt::TabFocus);
    m_toggle->setIconSize(iconSizeIn(this, 14, 14));
    connect(m_toggle, &QToolButton::clicked, this, [this] { toggle(); });
    row->addWidget(m_toggle);
    m_icon = new QLabel(m_heading);
    m_icon->setObjectName(QStringLiteral("parameterFormSectionIcon_%1").arg(group));
    row->addWidget(m_icon);
    m_title = new QLabel(m_heading);
    m_title->setObjectName(QStringLiteral("parameterFormSectionTitle_%1").arg(group));
    // A section heading (docs/ui-conventions.md, Typography): 0.85 of the
    // text, DemiBold, the secondary text's color, the label as written.
    QFont font = m_title->font();
    if (font.pointSizeF() > 0) {
      font.setPointSizeF(font.pointSizeF() * 0.85);
    } else {
      font.setPixelSize(std::max(1, static_cast<int>(std::lround(font.pixelSize() * 0.85))));
    }
    font.setWeight(QFont::DemiBold);
    m_title->setFont(font);
    setRoleStyleSheet(m_title, quietTextRole());
    m_title->installEventFilter(this);
    m_icon->installEventFilter(this);
    row->addWidget(m_title);
    row->addStretch(1);
    layout->addWidget(m_heading);
    m_help = new QLabel(this);
    m_help->setObjectName(QStringLiteral("parameterFormSectionHelp_%1").arg(group));
    m_help->setWordWrap(true);
    setRoleStyleSheet(m_help, quietTextRole());
    // Under the title, as the rows are.
    m_help->setContentsMargins(sectionIndent(this), 0, 0, 0);
    layout->addWidget(m_help);
    m_body = new QWidget(this);
    m_body->setObjectName(QStringLiteral("parameterFormSectionBody_%1").arg(group));
    m_bodyLayout = new QVBoxLayout(m_body);
    // The rows under the heading's icon and title (sectionIndent).
    // No room under the last row: the layouts' spacing is between sections.
    m_bodyLayout->setContentsMargins(sectionIndent(this), 0, 0, 0);
    m_bodyLayout->setSpacing(form->m_compact ? kCompactSpacing : kRowSpacing);
    layout->addWidget(m_body);
  }

  QWidget* body() const { return m_body; }
  QVBoxLayout* bodyLayout() const { return m_bodyLayout; }
  QToolButton* toggleButton() const { return m_toggle; }
  bool expanded() const { return m_expanded; }

  void setSection(const Section& section, bool expanded) {
    m_title->setText(section.shownLabel());
    m_toggle->setAccessibleName(section.shownLabel());
    const QIcon icon = section.icon.isEmpty() ? QIcon() : themeIcon(section.icon);
    if (icon.isNull()) {
      m_icon->clear();
      m_icon->hide();
    } else {
      const int size = iconSizeIn(this, 16);
      m_icon->setPixmap(icon.pixmap(size, size));
      m_icon->show();
    }
    m_helpText = section.help;
    m_help->setText(section.help);
    setExpanded(expanded);
    setVisible(section.visible);
  }

  void setExpanded(bool expanded) {
    m_expanded = expanded;
    m_toggle->setArrowType(expanded ? Qt::DownArrow : Qt::RightArrow);
    m_toggle->setToolTip(expanded ? ParameterForm::tr("Collapse") : ParameterForm::tr("Expand"));
    m_help->setVisible(expanded && !m_helpText.isEmpty());
    m_body->setVisible(expanded);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    // A click on the heading's title or icon folds it as its arrow does.
    if ((watched == m_title || watched == m_icon) && event->type() == QEvent::MouseButtonRelease &&
        static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton) {
      toggle();
      return true;
    }
    return QWidget::eventFilter(watched, event);
  }

private:
  void toggle() {
    setExpanded(!m_expanded);
    m_form->m_expanded.insert(m_group, m_expanded);
    qDebug().noquote() << QStringLiteral("%1 section %2 %3")
                              .arg(m_form->m_logName, m_group,
                                   m_expanded ? QStringLiteral("expanded") : QStringLiteral("collapsed"));
    emit m_form->layoutChanged();
  }

  ParameterForm* m_form;
  QString m_group;
  QWidget* m_heading = nullptr;
  QToolButton* m_toggle = nullptr;
  QLabel* m_icon = nullptr;
  QLabel* m_title = nullptr;
  QLabel* m_help = nullptr;
  QWidget* m_body = nullptr;
  QVBoxLayout* m_bodyLayout = nullptr;
  QString m_helpText;
  bool m_expanded = true;
};

namespace {
// The field rows in the form's order (the fields of no group, then each
// section's, depth first), for the layout and its log.
void rowsInOrder(const QHash<QString, FieldRow*>& rows, const QVector<Field>& fields,
                 const QVector<Section>& sections, QVector<FieldRow*>& out) {
  for (const Field& field : fields) {
    if (FieldRow* row = rows.value(field.name); row != nullptr) {
      out << row;
    }
  }
  for (const Section& section : sections) {
    rowsInOrder(rows, section.fields, section.sections, out);
  }
}
} // namespace

QToolButton* fxButton(QWidget* parent) {
  auto* button = new QToolButton(parent);
  button->setAutoRaise(true);
  button->setToolButtonStyle(Qt::ToolButtonTextOnly);
  button->setText(QStringLiteral("fx"));
  QFont font = button->font();
  font.setBold(true);
  font.setItalic(true);
  button->setFont(font);
  button->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
  return button;
}

} // namespace forms

using forms::ColumnLabel;
using forms::FieldRow;
using forms::FormCheck;
using forms::LabelledRow;
using forms::SectionBox;
using forms::kCompactLabelMost;
using forms::kCompactSpacing;
using forms::kCompactWide;
using forms::kLabelMost;
using forms::kLabelShare;
using forms::kRowSpacing;

namespace {

// A field's value as the form shows it, for the mark of one that is not
// applied (mitcad#6708).
QString shownValue(const forms::Field& field) {
  if (field.control() == forms::Control::CheckBox) {
    return field.checked() ? ParameterForm::tr("on") : ParameterForm::tr("off");
  }
  const int index = field.choiceIndex();
  return index >= 0 ? field.choices.at(index).shown() : field.text;
}

// parameterExpression's value as a text, for the log.
QString expressionText(const QJsonValue& expression) {
  return expression.isDouble() ? forms::numberText(expression.toDouble()) : expression.toString();
}

} // namespace

ParameterForm::ParameterForm(Sink sink, QWidget* parent) : QWidget(parent), m_sink(std::move(sink)) {
  setObjectName(QStringLiteral("parameterForm"));
  // The form's content at most kWidth wide, at the left of whatever room
  // the owner gives it (docs/ui-conventions.md, "A parameter form"): the
  // page takes the room up to its maximum, the stretch after it the rest.
  auto* outer = new QHBoxLayout(this);
  outer->setContentsMargins(0, 0, 0, 0);
  outer->setSpacing(0);
  m_page = new QWidget(this);
  m_page->setObjectName(QStringLiteral("parameterFormPage"));
  m_page->setMaximumWidth(kWidth);
  outer->addWidget(m_page, 1);
  outer->addStretch(0);
  auto* layout = new QVBoxLayout(m_page);
  m_pageLayout = layout;
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(kRowSpacing);

  // The owner's rows (addLeadingRow), none at first.
  m_ownerRows = new QWidget(m_page);
  m_ownerRows->setObjectName(QStringLiteral("parameterFormLeadingRows"));
  m_ownerLayout = new QVBoxLayout(m_ownerRows);
  m_ownerLayout->setContentsMargins(0, 0, 0, 0);
  m_ownerLayout->setSpacing(kRowSpacing);
  m_ownerRows->hide();
  layout->addWidget(m_ownerRows);

  // The configuration's rows (docs/ui-conventions.md, Configurations: an
  // open table's Preset chooser, a closed table's Row chooser where its
  // options do not choose the row), its label in the form's label column;
  // setForm gives its words.
  m_rowLine = new LabelledRow(m_page);
  ColumnLabel* rowLabel = m_rowLine->label();
  rowLabel->setObjectName(QStringLiteral("parameterFormConfigurationRowLabel"));
  rowLabel->setText(forms::rowChooserLabel(forms::RowChoice::Preset));
  m_rowLabel = rowLabel;
  m_rows = new QComboBox(m_rowLine);
  m_rows->setObjectName(QStringLiteral("parameterFormConfigurationRow"));
  m_rows->setAccessibleName(rowLabel->text());
  m_rows->setToolTip(forms::rowChooserTip(forms::RowChoice::Preset));
  m_rows->setPlaceholderText(forms::noRowText(forms::RowChoice::Preset));
  forms::normalSize(m_rows);
  // As narrow as the fields' drop-downs may be, not as its longest row
  // when it was first shown (mitcad#5566): whether its value shows whole is
  // updateLabelColumn's, which puts its label above it when it does not.
  m_rows->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_rows->setMinimumContentsLength(6);
  m_rows->setMinimumWidth(uiRoomSize(forms::kControlLeast));
  rowLabel->setBuddy(m_rows);
  m_rowLine->addControl(m_rows);
  // The fields' buttons' room after it, so that it ends where the fields'
  // controls end (updateLabelColumn sets its width).
  auto* rowRoom = new QWidget(m_rowLine);
  m_rowLine->addTrailing(rowRoom);
  m_trailing << rowRoom;
  connect(m_rows, &QComboBox::activated, this, [this](int index) {
    const QString row = m_rows->itemData(index).toString();
    if (row.isEmpty() || row == m_form.row) {
      return;
    }
    qDebug().noquote() << QStringLiteral("%1 row chosen: %2").arg(m_logName, row);
    send(forms::applyRowCommand(row));
  });
  m_rowLine->hide();
  layout->addWidget(m_rowLine);

  // The last edit's notice, which takes no room while empty.
  m_notice = new QLabel(m_page);
  m_notice->setObjectName(QStringLiteral("parameterFormNotice"));
  m_notice->setWordWrap(true);
  m_notice->hide();
  layout->addWidget(m_notice);
  m_problems = new QLabel(m_page);
  m_problems->setObjectName(QStringLiteral("parameterFormProblems"));
  m_problems->setWordWrap(true);
  setWarningStyleSheet(m_problems);
  m_problems->hide();
  layout->addWidget(m_problems);
  m_empty = new QLabel(m_page);
  m_empty->setObjectName(QStringLiteral("parameterFormEmpty"));
  m_empty->setWordWrap(true);
  setRoleStyleSheet(m_empty, quietTextRole());
  m_empty->setText(tr("No published parameters yet."));
  layout->addWidget(m_empty);

  m_top = new QWidget(m_page);
  m_top->setObjectName(QStringLiteral("parameterFormFields"));
  m_topLayout = new QVBoxLayout(m_top);
  m_topLayout->setContentsMargins(0, 0, 0, 0);
  m_topLayout->setSpacing(kRowSpacing);
  m_top->hide();
  layout->addWidget(m_top);
  m_body = new QWidget(m_page);
  m_body->setObjectName(QStringLiteral("parameterFormSections"));
  m_bodyLayout = new QVBoxLayout(m_body);
  m_bodyLayout->setContentsMargins(0, 0, 0, 0);
  m_bodyLayout->setSpacing(kRowSpacing);
  layout->addWidget(m_body);
  // A closed table whose options choose the row (forms::RowChoice::Shown):
  // that row under the fields, read-only, its designation or else its
  // name; no room while there is none.
  m_shownRow = new QLabel(m_page);
  m_shownRow->setObjectName(QStringLiteral("parameterFormShownRow"));
  m_shownRow->setWordWrap(true);
  m_shownRow->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_shownRow->hide();
  layout->addWidget(m_shownRow);
  // The rules' warnings (mitcad#2691) under the fields: a Warning in its
  // box with the level's icon and word (docs/ui-conventions.md, Messages
  // and severity), as wide as the form, taking no room while there is
  // none. The fields they are about carry the warning's icon too.
  m_warnings = new QLabel(m_page);
  m_warnings->setObjectName(QStringLiteral("parameterFormWarnings"));
  m_warnings->setWordWrap(true);
  m_warnings->setTextFormat(Qt::RichText);
  m_warnings->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
  setWarningStyleSheet(m_warnings,
                       QStringLiteral("QLabel { color: %1; background: %2; border-radius: 6px; padding: 4px 6px; }"),
                       ColorRole::WarningFill);
  m_warnings->hide();
  layout->addWidget(m_warnings);
  layout->addStretch(1);
}

void ParameterForm::setCompact(bool compact) {
  m_compact = compact;
  const int spacing = compact ? kCompactSpacing : kRowSpacing;
  for (QVBoxLayout* layout : {m_pageLayout, m_ownerLayout, m_topLayout, m_bodyLayout}) {
    layout->setSpacing(spacing);
  }
}

void ParameterForm::setLogName(const QString& name) { m_logName = name; }

QWidget* ParameterForm::addLeadingRow(const QString& label, QWidget* control) {
  auto* row = new LabelledRow(m_ownerRows);
  row->setObjectName(QStringLiteral("parameterFormLeadingRow_%1").arg(m_ownerLabels.size()));
  control->setParent(row);
  forms::normalSize(control);
  ColumnLabel* text = row->label();
  text->setText(label);
  text->setBuddy(control);
  // On the control's first line when it has several (an owner's choices
  // one under the other in a narrow form): at the row's top, as high as
  // the control's one line, its text centred there.
  text->setMinimumHeight(control->minimumSizeHint().height());
  row->setLabelAlignment(Qt::AlignTop);
  row->addControl(control);
  // The fields' buttons' room after it, as the rows' drop-down's.
  auto* room = new QWidget(row);
  row->addTrailing(room);
  m_trailing << room;
  m_ownerLayout->addWidget(row);
  m_ownerLabels << text;
  m_ownerLines << row;
  m_ownerRows->show();
  if (auto* combo = qobject_cast<QComboBox*>(control); combo != nullptr) {
    // Its choices and its value decide whether it shows whole on its line.
    connect(combo, &QComboBox::currentTextChanged, this, &ParameterForm::relayout);
    connect(combo->model(), &QAbstractItemModel::rowsInserted, this, &ParameterForm::relayout);
    connect(combo->model(), &QAbstractItemModel::rowsRemoved, this, &ParameterForm::relayout);
    connect(combo->model(), &QAbstractItemModel::modelReset, this, &ParameterForm::relayout);
  }
  updateLabelColumn();
  return row;
}

void ParameterForm::relayout() { updateLabelColumn(); }

ParameterForm::~ParameterForm() = default;

void ParameterForm::setEmptyText(const QString& text) { m_empty->setText(text); }

void ParameterForm::setPictureFolder(const QString& folder) { m_pictureFolder = folder; }

void ParameterForm::setForm(const QJsonObject& json) {
  // The keyboard goes back to the control of the same name if the one that
  // had it is made again.
  QWidget* focused = QApplication::focusWidget();
  const QString focusName = focused != nullptr && isAncestorOf(focused) ? focused->objectName() : QString();
  m_json = json;
  m_form = forms::readForm(json);
  annotate(m_form.fields, m_form.sections);

  // The rows, made again only when they changed.
  QStringList names;
  for (const forms::Row& row : std::as_const(m_form.rows)) {
    names << row.name;
  }
  QStringList shown;
  for (int i = 0; i < m_rows->count(); ++i) {
    shown << m_rows->itemData(i).toString();
  }
  {
    const QSignalBlocker blocker(m_rows);
    if (names != shown) {
      m_rows->clear();
      for (const forms::Row& row : std::as_const(m_form.rows)) {
        m_rows->addItem(row.name, row.name);
        if (!row.designation.isEmpty() && row.designation != row.name) {
          m_rows->setItemData(m_rows->count() - 1, row.designation, Qt::ToolTipRole);
        }
      }
    }
    m_rows->setCurrentIndex(m_rows->findData(m_form.row));
  }
  // The rows' words by the table (docs/ui-conventions.md, Configurations):
  // an open table's presets, a closed table's rows chosen by name, or the
  // row its options chose shown under the fields.
  const forms::RowChoice choice = m_form.rowChoice();
  const bool chooser = choice == forms::RowChoice::Preset || choice == forms::RowChoice::Row;
  if (chooser) {
    m_rowLabel->setText(forms::rowChooserLabel(choice));
    m_rows->setAccessibleName(forms::rowChooserLabel(choice));
    m_rows->setToolTip(forms::rowChooserTip(choice));
    m_rows->setPlaceholderText(forms::noRowText(choice));
  }
  m_rowLine->setVisible(chooser);
  const forms::Row* chosen = choice == forms::RowChoice::Shown ? m_form.findRow(m_form.row) : nullptr;
  const QString shownText = chosen == nullptr  ? QString()
                            : m_designationOnly ? forms::cardDesignation(m_form)
                                                : forms::shownRow(chosen->name, chosen->designation);
  if (!shownText.isEmpty()) {
    m_shownRow->setText(shownText);
    m_shownRow->setToolTip(forms::shownRowTip(chosen->name));
    m_shownRow->setAccessibleName(m_shownRow->text());
  } else {
    m_shownRow->clear();
  }
  m_shownRow->setVisible(!shownText.isEmpty());
  const QString rowsLog =
      QStringLiteral("%1%2").arg(forms::rowChoiceName(choice),
                                 !shownText.isEmpty() ? QStringLiteral(" ") + shownText
                                 : chooser            ? QStringLiteral(" ") + m_rowLabel->text()
                                                      : QString());
  if (rowsLog != m_loggedRows) {
    m_loggedRows = rowsLog;
    qDebug().noquote() << QStringLiteral("%1 rows: %2").arg(m_logName, rowsLog);
  }
  m_problems->setText(m_form.problems.join(QLatin1Char('\n')));
  m_problems->setVisible(!m_form.problems.isEmpty());
  const QString warnings = m_form.warnings.join(QLatin1Char('\n'));
  if (warnings != m_loggedWarnings) {
    m_loggedWarnings = warnings;
    if (m_form.warnings.isEmpty()) {
      m_warnings->clear();
    } else {
      // Each message as a sentence (Text style rule 5), a line each.
      QStringList sentences;
      for (const QString& message : std::as_const(m_form.warnings)) {
        sentences << forms::sentence(message).toHtmlEscaped();
      }
      const QString lines = sentences.join(QStringLiteral("<br>"));
      const QString word = noticeLevelWord(NoticeLevel::Warning);
      m_warnings->setText(
          QStringLiteral("%1&nbsp;<b>%2:</b> %3").arg(noticeIconHtml(NoticeLevel::Warning), word, lines));
      const QString plain = m_form.warnings.join(QStringLiteral("; "));
      m_warnings->setAccessibleName(noticeLevelText(NoticeLevel::Warning, plain));
      qDebug().noquote() << QStringLiteral("%1 warnings: %2").arg(m_logName, logname::text(plain));
    }
  }
  m_warnings->setVisible(!m_form.warnings.isEmpty());

  QHash<QString, FieldRow*> oldRows;
  std::swap(oldRows, m_fieldRows);
  QHash<QString, SectionBox*> oldSections;
  std::swap(oldSections, m_sections);
  place(m_top, m_topLayout, m_form.fields, {}, 0, oldRows, oldSections);
  // The sections' own fields are one level in (place adds one per section).
  place(m_body, m_bodyLayout, {}, m_form.sections, 0, oldRows, oldSections);
  // What the form no longer has.
  for (FieldRow* row : std::as_const(oldRows)) {
    row->hide();
    row->deleteLater();
  }
  for (SectionBox* box : std::as_const(oldSections)) {
    box->hide();
    box->deleteLater();
  }
  updateLabelColumn();
  m_top->setVisible(!m_form.fields.isEmpty());
  m_empty->setVisible(m_form.isEmpty());
  if (!focusName.isEmpty() && QApplication::focusWidget() != focused) {
    if (auto* again = findChild<QWidget*>(focusName); again != nullptr && again->isVisible()) {
      again->setFocus(Qt::OtherFocusReason);
    }
  }
  const QString logged = forms::formLog(m_form);
  if (logged != m_loggedForm) {
    m_loggedForm = logged;
    qDebug().noquote() << QStringLiteral("%1: %2").arg(m_logName, logged);
  }
  emit layoutChanged();
}

void ParameterForm::annotate(QVector<forms::Field>& fields, QVector<forms::Section>& sections) const {
  for (forms::Field& field : fields) {
    field.bindable = m_bindable && m_bindable(field);
    field.binding = field.bindable ? m_bindings.value(field.name) : QString();
    if (field.bindable && field.binding.isEmpty() && field.name == m_starting) {
      // A binding just started: the value to type the formula over.
      field.binding = field.expression.trimmed().isEmpty() ? field.text : field.expression;
    }
    const forms::Field* own = m_applied ? m_applied->field(field.name) : nullptr;
    field.unapplied = own != nullptr && (own->expression != field.expression || own->text != field.text);
    field.applied = field.unapplied ? shownValue(*own) : QString();
  }
  for (forms::Section& section : sections) {
    annotate(section.fields, section.sections);
  }
}

void ParameterForm::setBindable(Bindable bindable) {
  m_bindable = std::move(bindable);
  updateLabelColumn(); // the fx button's room after the leading rows
}

void ParameterForm::setBindings(const QHash<QString, QString>& bindings) { m_bindings = bindings; }

void ParameterForm::setBindingEditor(BindingEditor editor) { m_bindingEditor = std::move(editor); }

void ParameterForm::startBinding(const QString& name) {
  m_starting = name;
  qDebug().noquote() << QStringLiteral("%1 binding started: %2").arg(m_logName, name);
  // Out of the button's own handling: the row is made again.
  QTimer::singleShot(0, this, [this, name] {
    setForm(m_json);
    if (FieldRow* row = m_fieldRows.value(name); row != nullptr && row->bindingField() != nullptr) {
      row->bindingField()->setFocus(Qt::OtherFocusReason);
      row->bindingField()->selectAll();
    }
  });
}

void ParameterForm::cancelBinding() {
  if (m_starting.isEmpty()) {
    return;
  }
  m_starting.clear();
  QTimer::singleShot(0, this, [this] { setForm(m_json); });
}

void ParameterForm::edited(const QString& name, const QString& expression) {
  m_starting.clear();
  if (expression.isEmpty()) {
    qDebug().noquote() << QStringLiteral("%1 unbound: %2").arg(m_logName, name);
  } else {
    qDebug().noquote() << QStringLiteral("%1 bound: %2 = %3").arg(m_logName, name, expression);
  }
  clearNotice();
  // The owner gives the form again (later, as for a command): the rows it
  // replaces go only once the event loop runs.
  emit bindingEdited(name, expression);
}

void ParameterForm::place(QWidget* container, QVBoxLayout* layout, const QVector<forms::Field>& fields,
                          const QVector<forms::Section>& sections, int depth, QHash<QString, FieldRow*>& oldRows,
                          QHash<QString, SectionBox*>& oldSections) {
  // The layout's items are taken out (not their widgets) and put in again
  // in the form's order.
  while (QLayoutItem* item = layout->takeAt(0)) {
    delete item;
  }
  layout->setSpacing(m_compact ? kCompactSpacing : kRowSpacing);
  for (const forms::Field& field : fields) {
    FieldRow* row = oldRows.take(field.name);
    if (row != nullptr && row->shape() != field.shape()) {
      row->hide();
      row->deleteLater();
      row = nullptr;
    }
    if (row != nullptr && row->parentWidget() != container) {
      row->setParent(container);
    }
    if (row == nullptr) {
      row = new FieldRow(this, field, depth, container);
    }
    row->setDepth(depth);
    layout->addWidget(row);
    row->setField(field);
    m_fieldRows.insert(field.name, row);
  }
  for (const forms::Section& section : sections) {
    SectionBox* box = oldSections.take(section.group);
    if (box != nullptr && box->parentWidget() != container) {
      box->setParent(container);
    }
    if (box == nullptr) {
      box = new SectionBox(this, section.group, container);
    }
    layout->addWidget(box);
    box->setSection(section, m_expanded.value(section.group, !section.collapsed));
    m_sections.insert(section.group, box);
    place(box->body(), box->bodyLayout(), section.fields, section.sections, depth + 1, oldRows, oldSections);
  }
}

void ParameterForm::updateLabelColumn() {
  if (m_layingOut) {
    return;
  }
  m_layingOut = true;
  // The leading rows' and the rows' drop-down's controls end where the
  // fields' controls end: the room of a field row's reset button, fx button
  // (a bindable form) and help mark after them, less the spacing before it.
  const int button = forms::rowButtonSide(this);
  int room = button + kRowSpacing + button;
  if (m_bindable) {
    if (m_fxProbe == nullptr) {
      m_fxProbe = forms::fxButton(m_page);
      m_fxProbe->hide();
    }
    room += kRowSpacing + m_fxProbe->sizeHint().width();
  }
  for (QWidget* trailing : std::as_const(m_trailing)) {
    trailing->setFixedWidth(room);
  }
  // Every row with a label: the owner's, the rows' drop-down, the fields
  // (hidden ones too, so that a row shown or hidden moves nothing), each
  // in its group, which is laid out as one (mitcad#5566: one section's
  // rows were in line, stacked and elided by a pixel or two): the leading
  // rows with the rows' drop-down, the fields of no group, and each
  // section's own fields.
  struct Line {
    LabelledRow* row;
    int depth;
    QString name;
    int need;  // the control's width that shows its value whole, and at least the width the line gives it
    int value; // the width of the value shown now (a check box's text wrapped at its words)
    int group;
    FormCheck* check = nullptr; // a check box, whose text wraps (mitcad#5610)
    // As need and value where a wide card's texts wrap on their lines
    // (mitcad#6341): a check box's text wrapped at its words, a drop-down as
    // wide as its style needs to draw its choice whole.
    int leastNeed = 0;
    int leastValue = 0;
  };
  QVector<Line> lines;
  QVector<const QWidget*> containers; // each group's
  const auto groupOf = [&containers](const QWidget* container) {
    qsizetype at = containers.indexOf(container);
    if (at < 0) {
      at = containers.size();
      containers << container;
    }
    return static_cast<int>(at);
  };
  for (LabelledRow* row : std::as_const(m_ownerLines)) {
    const QWidget* owned = row->label()->buddy();
    const int least = forms::leastWidth(owned);
    int need = least;
    int value = need;
    int leastNeed = need;
    int leastValue = need;
    if (const QComboBox* combo = forms::comboIn(owned); combo != nullptr) {
      // Its longest choice whole, as a field's drop-down (mitcad#5566:
      // Insert from Library's Version was measured by its holder, whose
      // size was its drop-down's of an earlier component).
      need = std::max(need, forms::comboNeed(combo, true));
      value = forms::comboNeed(combo, false);
      leastNeed = std::max(least, forms::comboLeast(combo, true));
      leastValue = forms::comboLeast(combo, false);
    } else if (owned != nullptr) {
      need = std::max(need, owned->minimumSizeHint().width());
      value = need;
      leastNeed = need;
      leastValue = need;
    }
    lines.append({row, 0, row->label()->text(), need, value, groupOf(m_page), nullptr, leastNeed, leastValue});
  }
  lines.append({m_rowLine, 0, m_rowLabel->text(),
                std::max(forms::comboNeed(m_rows, true), forms::leastWidth(m_rows)), forms::comboNeed(m_rows, false),
                groupOf(m_page), nullptr, std::max(forms::comboLeast(m_rows, true), forms::leastWidth(m_rows)),
                forms::comboLeast(m_rows, false)});
  QVector<FieldRow*> ordered;
  forms::rowsInOrder(m_fieldRows, m_form.fields, m_form.sections, ordered);
  for (FieldRow* row : std::as_const(ordered)) {
    const int need = std::max(row->wholeWidth(true), row->leastWidth());
    const int value = row->wrappedWidth(row->wholeWidth(false));
    const auto* combo = row->field().binding.isEmpty() ? qobject_cast<const QComboBox*>(row->control()) : nullptr;
    lines.append({row, row->depth(), row->field().name, need, value, groupOf(row->parentWidget()), row->check(),
                  combo != nullptr ? std::max(forms::comboLeast(combo, true), row->leastWidth())
                                   : row->wrappedWidth(need),
                  combo != nullptr ? forms::comboLeast(combo, false) : value});
  }
  const std::size_t groupCount = static_cast<std::size_t>(containers.size());
  // The form's width once it has one (shown); before, every label in the
  // column as wide as the longest up to its most, as the form starts.
  const int indent = forms::sectionIndent(this);
  const int across = isVisible() ? std::min(width(), kWidth) : 0;
  // The column's most: the full one, or the narrow card's in a compact form
  // narrower than kCompactWide (mitcad#5869), so that one limit decides the
  // whole form at its width.
  const int most = m_compact && across < kCompactWide ? kCompactLabelMost : kLabelMost;
  // After the control: the spacing and the row's buttons.
  const int after = kRowSpacing + room;
  const auto natural = [](const Line& entry) { return entry.row->label()->naturalWidth(); };
  const auto labelled = [](const Line& entry) { return !entry.row->label()->text().isEmpty(); };
  // How far a row's label reaches from the form's left.
  const auto reach = [&](const Line& entry) { return entry.depth * indent + natural(entry); };
  // The label column's share of a narrow form (below).
  const int share = across > 0 ? std::min(most, static_cast<int>(across * kLabelShare)) : most;
  // The owner's rows lined up with the form (mitcad#5567), one more group
  // of the layout (mitcad#5731): the label column their labels need (their
  // controls' start less the spacing), and their widest control's least
  // width on its line.
  const bool outerRows = m_outerControlsStart > 0;
  const int outerReach = std::max(0, m_outerControlsStart - kRowSpacing);
  // The label column: the longest label of the groups on their lines, the
  // owner's rows' too where they are on theirs.
  const auto columnOf = [&](const std::vector<bool>& inLine, bool outerLine) {
    int column = outerLine ? outerReach : 0;
    for (const Line& entry : std::as_const(lines)) {
      if (inLine[static_cast<std::size_t>(entry.group)] && labelled(entry)) {
        column = std::max(column, entry.depth * indent + std::min(natural(entry), most));
      }
    }
    return column;
  };
  // Whether a row's control has the room on its line, past the column and
  // the spacing between the label and the control (the width the row gives
  // it, as logged below: mitcad#3060, a drop-down 1-8 px narrower than its
  // value was kept on the line, cut). `need` counts the least width the
  // line gives the control, so that the label keeps the column's width.
  const auto fits = [&](const Line& entry, int column) {
    return across - column - kRowSpacing - after >= entry.need;
  };
  // The column each group's labels need on their lines: its longest
  // label's reach.
  std::vector<int> groupReach(groupCount, 0);
  for (const Line& entry : std::as_const(lines)) {
    if (labelled(entry)) {
      auto& longest = groupReach[static_cast<std::size_t>(entry.group)];
      longest = std::max(longest, reach(entry));
    }
  }
  // The groups on their lines with a column of `limit`: each whose labels
  // reach no further and whose controls have their room past it.
  const auto layOut = [&](int limit) {
    std::vector<bool> inLine(groupCount, false);
    for (std::size_t group = 0; group < groupCount; ++group) {
      if (groupReach[group] > limit) {
        continue;
      }
      bool fit = true;
      for (const Line& entry : std::as_const(lines)) {
        fit = fit && (static_cast<std::size_t>(entry.group) != group || fits(entry, limit));
      }
      inLine[group] = fit;
    }
    return inLine;
  };
  // The rows a layout keeps on their lines: the labelled ones, and all.
  const auto rowsInLine = [&](const std::vector<bool>& inLine, bool labelledOnly) {
    int count = 0;
    for (const Line& entry : std::as_const(lines)) {
      count += inLine[static_cast<std::size_t>(entry.group)] && (!labelledOnly || labelled(entry)) ? 1 : 0;
    }
    return count;
  };
  // The owner's rows on their lines with a column of `limit` and the form's
  // groups `inLine`: their labels within it, their controls with their room
  // past it, and a labelled row of the form on its line with them, so that
  // their column is one the form's rows use (mitcad#5731: with every row
  // of the bin's form stacked, the card's own fields started at a column of
  // their own, about 48 px right of the form's stacked controls).
  // A row of the form counts there where it is not hidden (a field shown
  // now, the rows' drop-down while there are rows; a folded section's rows
  // count, which show in that column once it opens).
  const auto formRowOnLine = [&](const std::vector<bool>& inLine) {
    return std::any_of(lines.cbegin(), lines.cend(), [&](const Line& entry) {
      return inLine[static_cast<std::size_t>(entry.group)] && labelled(entry) && !entry.row->isHidden();
    });
  };
  const auto outerOnLines = [&](const std::vector<bool>& inLine, int limit) {
    return outerRows && outerReach <= limit && across - limit - kRowSpacing - after >= m_outerControlsNeed &&
           formRowOnLine(inLine);
  };
  // The groups on their lines with a column of `limit` where their texts may
  // wrap on them (mitcad#6341): each whose labels are within the column's
  // most and fit `limit`, on one line or wrapped at their words, and whose
  // controls have their least room past it.
  const auto layOutWrapped = [&](int limit) {
    std::vector<bool> inLine(groupCount, true);
    for (const Line& entry : std::as_const(lines)) {
      const int labelRoom = limit - entry.depth * indent;
      const bool labelFits = !labelled(entry) || reach(entry) <= limit ||
                             (reach(entry) <= most && entry.row->label()->wrappedHeight(labelRoom) > 0);
      if (!labelFits || across - limit - kRowSpacing - after < entry.leastNeed) {
        inLine[static_cast<std::size_t>(entry.group)] = false;
      }
    }
    return inLine;
  };
  std::vector<bool> inLine(groupCount, true);
  bool wrapped = false; // the texts of the rows on their lines may wrap
  bool outerLine = outerRows && outerReach <= most;
  int start = 0;
  if (across > 0) {
    // One decision for the form's column (mitcad#5566, docs/ui-reference/
    // forms.md, A narrow form): first its whole most, as wide as the
    // longest label of the groups up to it, so that a room with space for
    // every label and control stacks no row; then, where that leaves more
    // rows on their lines, of the columns its groups' labels need up to its
    // share of the form's width, the one that keeps the most, a narrower
    // one at a tie. Each is measured with the labels of the groups it keeps
    // (mitcad#5610: Insert from Library's Size never came back once every
    // group had gone above its controls, as its column was then measured
    // without its own labels).
    // The owner's rows (mitcad#5731) count as one more group: their labels'
    // column within the whole most, and one more of the share's columns
    // tried.
    int whole = outerRows && outerReach <= most ? outerReach : 0;
    for (const int longest : groupReach) {
      if (longest <= most) {
        whole = std::max(whole, longest);
      }
    }
    inLine = layOut(whole);
    outerLine = outerOnLines(inLine, whole);
    int bestRows = rowsInLine(inLine, true) + (outerLine ? 1 : 0);
    int bestAll = rowsInLine(inLine, false) + (outerLine ? 1 : 0);
    int bestColumn = columnOf(inLine, outerLine);
    std::vector<int> limits{0};
    for (const int longest : groupReach) {
      if (longest <= share) {
        limits.push_back(longest);
      }
    }
    if (outerRows && outerReach <= share) {
      limits.push_back(outerReach);
    }
    bool narrowed = false;
    for (const int limit : limits) {
      const std::vector<bool> trial = layOut(limit);
      const bool trialOuter = outerOnLines(trial, limit);
      const int rows = rowsInLine(trial, true) + (trialOuter ? 1 : 0);
      const int all = rowsInLine(trial, false) + (trialOuter ? 1 : 0);
      const int column = columnOf(trial, trialOuter);
      const bool more = rows > bestRows || (rows == bestRows && all > bestAll);
      const bool narrower = narrowed && rows == bestRows && all == bestAll && column < bestColumn;
      if (more || narrower) {
        bestRows = rows;
        bestAll = all;
        bestColumn = column;
        inLine = trial;
        outerLine = trialOuter;
        narrowed = true;
      }
    }
    start = bestColumn;
    // A wide card (mitcad#6341: Place Component's and Edit Options' at a
    // Command panel of 480 px) stacks no row for a few px: where a row is
    // still stacked, the texts wrap at their words on their lines, in the
    // widest column, so the fewest labels wrapped, that keeps the most rows
    // there: the whole most (the check boxes' texts alone wrapped), or what
    // a group's controls (or the owner's fields) leave.
    if (m_compact && across >= kCompactWide &&
        std::find(inLine.cbegin(), inLine.cend(), false) != inLine.cend()) {
      std::vector<int> columns{whole};
      const auto leftBy = [&](int need) { columns.push_back(std::min(whole, across - kRowSpacing - after - need)); };
      for (std::size_t group = 0; group < groupCount; ++group) {
        int need = 0;
        for (const Line& entry : std::as_const(lines)) {
          if (static_cast<std::size_t>(entry.group) == group) {
            need = std::max(need, entry.leastNeed);
          }
        }
        leftBy(need);
      }
      if (outerRows) {
        leftBy(m_outerControlsNeed);
      }
      std::sort(columns.begin(), columns.end(), std::greater<int>());
      for (const int limit : columns) {
        if (limit <= 0) {
          break;
        }
        const std::vector<bool> trial = layOutWrapped(limit);
        const bool trialOuter = outerOnLines(trial, limit);
        const int rows = rowsInLine(trial, true) + (trialOuter ? 1 : 0);
        const int all = rowsInLine(trial, false) + (trialOuter ? 1 : 0);
        if (rows > bestRows || (rows == bestRows && all > bestAll)) {
          bestRows = rows;
          bestAll = all;
          inLine = trial;
          outerLine = trialOuter;
          wrapped = true;
          // As wide as its labels on one line, the whole limit where one wraps.
          start = std::min(limit, columnOf(trial, trialOuter));
        }
      }
    }
  } else {
    start = columnOf(inLine, outerLine);
  }
  // A row with its label above whose value does not show whole beside the
  // row's buttons either: every row with its label above has its buttons
  // above with it, the controls taking the rows' whole width (the
  // Configuration panel's Holes, mitcad#5566), so that the form's stacked
  // rows are all laid out alike.
  bool buttonsAbove = false;
  if (across > 0) {
    for (const Line& entry : std::as_const(lines)) {
      if (!inLine[static_cast<std::size_t>(entry.group)] && labelled(entry) &&
          across - entry.depth * indent - after < entry.need) {
        buttonsAbove = true;
      }
    }
  }
  m_labelColumn = start;
  // The controls' columns as the owner's rows line up with them
  // (mitcad#5567): a row on its line has its control after the column and
  // the spacing; every control ends before the rows' buttons. No start
  // while no labelled row of the form is on its line (mitcad#5731: the
  // column was reported with every row stacked, and the card's own fields
  // lined up with a column no row of the form used). The owner's rows
  // under their labels end where the form's stacked controls do: across
  // the row where the buttons are above them.
  const int controlsStart = across > 0 && formRowOnLine(inLine) ? start + kRowSpacing : -1;
  const bool outerOn = across > 0 && outerLine;
  const int controlsEnd = across <= 0 ? -1 : !outerOn && buttonsAbove ? across : across - after;
  const bool columnsMoved =
      controlsStart != m_controlsStart || controlsEnd != m_controlsEnd || outerOn != m_outerInLine;
  m_controlsStart = controlsStart;
  m_controlsEnd = controlsEnd;
  m_outerInLine = outerOn;
  QStringList logged;
  for (const Line& entry : std::as_const(lines)) {
    ColumnLabel* label = entry.row->label();
    const auto group = static_cast<std::size_t>(entry.group);
    const bool stacked = !inLine[group];
    entry.row->setRowLayout(!stacked       ? forms::RowLayout::InLine
                            : buttonsAbove ? forms::RowLayout::ButtonsAbove
                                           : forms::RowLayout::Stacked);
    const bool above = entry.row->rowLayout() == forms::RowLayout::ButtonsAbove;
    const int rowWidth = across - entry.depth * indent;
    // On the line, the label reaches the column; above the control, it is
    // as wide as it needs, beside the buttons the row draws when they are
    // above too: the room of those it never shows is the label's
    // (mitcad#5610: "Inside heig…" elided beside the room of a hidden reset
    // and fx button). Where the row is narrower still it wraps at its words
    // (mitcad#6199), elided only where one word is wider than its line.
    const int givenRoom = entry.row->givenButtonRoom();
    const int aboveRoom = std::max(0, rowWidth - (above ? after - givenRoom : 0));
    const int labelRoom =
        stacked ? (across > 0 ? aboveRoom : natural(entry)) : std::max(0, start - entry.depth * indent);
    const bool longer = labelled(entry) && natural(entry) > labelRoom;
    const int wrapHeight = longer && (stacked || wrapped) ? label->wrappedHeight(labelRoom) : 0;
    const bool elided = longer && wrapHeight == 0;
    entry.row->wrapLabel(wrapHeight);
    label->setColumn(stacked ? std::min(natural(entry), labelRoom) : labelRoom);
    label->setElided(elided);
    // The control's width as the row gives it (a check box's text wrapping
    // in it where it is longer, mitcad#5610, with the room of the buttons
    // it never shows where the form's buttons are above its controls).
    const int given = !stacked ? across - start - kRowSpacing - after
                      : above  ? rowWidth
                               : rowWidth - after + givenRoom;
    if (entry.check != nullptr) {
      const int line = entry.check->lineHeight();
      const bool wraps = across > 0 && !stacked && given < entry.check->lineWidth();
      entry.check->setRoom(across > 0 ? std::max(1, given) : 0, entry.row->buttonsOnFirstLine(wraps, line));
    }
    if (across <= 0 || !entry.row->isVisibleTo(this)) {
      continue;
    }
    logged << QStringLiteral("%1 layout: %2 label %3, value %4")
                  .arg(m_logName, entry.name,
                       elided    ? QStringLiteral("elided")
                       : stacked ? QStringLiteral("stacked")
                                 : QStringLiteral("whole"),
                       given >= (wrapped ? entry.leastValue : entry.value) ? QStringLiteral("whole")
                                                                           : QStringLiteral("cut"));
  }
  // Logged for UI tests when it changed (its lines in the form's order).
  const QString joined = logged.join(QLatin1Char('\n'));
  if (joined != m_loggedLayout) {
    m_loggedLayout = joined;
    for (const QString& entry : std::as_const(logged)) {
      qDebug().noquote() << entry;
    }
  }
  m_layingOut = false;
  if (columnsMoved) {
    emit columnsChanged();
  }
}

void ParameterForm::setOuterRows(int controlsStart, int controlsNeed) {
  const int start = std::max(0, controlsStart);
  const int need = std::max(0, controlsNeed);
  if (start != m_outerControlsStart || need != m_outerControlsNeed) {
    m_outerControlsStart = start;
    m_outerControlsNeed = need;
    updateLabelColumn();
  }
}

int ParameterForm::columnBeside(int across, int least, int extra, int besideLeast) {
  int width = static_cast<int>(across * kColumnShare);
  width = std::min(width, kWidth + extra);
  width = std::min(width, across - besideLeast);
  return std::max(width, least);
}

void ParameterForm::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  if (event->size().width() != event->oldSize().width()) {
    updateLabelColumn();
  }
}

void ParameterForm::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  updateLabelColumn();
}

void ParameterForm::setApplied(const QJsonObject& design) {
  if (design.isEmpty()) {
    m_applied.reset();
  } else {
    m_applied = forms::readForm(design);
  }
}

void ParameterForm::commitTyped() {
  for (FieldRow* row : std::as_const(m_fieldRows)) {
    row->commitTyped();
  }
}

void ParameterForm::dropTyped() {
  for (FieldRow* row : std::as_const(m_fieldRows)) {
    row->dropTyped();
  }
}

bool ParameterForm::typing() const {
  return std::any_of(m_fieldRows.cbegin(), m_fieldRows.cend(), [](const FieldRow* row) { return row->typing(); });
}

void ParameterForm::send(const QJsonObject& command) {
  const QJsonObject values = command.value(QStringLiteral("values")).toObject();
  if (m_holding && !values.isEmpty()) {
    for (auto it = values.constBegin(); it != values.constEnd(); ++it) {
      const forms::Field* field = m_form.field(it.key());
      const QString expression = field == nullptr       ? QString()
                                 : it.value().isNull() ? field->formula
                                                       : expressionText(forms::parameterExpression(*field, it.value()));
      qDebug().noquote() << QStringLiteral("%1 held: %2 = %3").arg(m_logName, it.key(), expression);
    }
    nameSent(command);
  } else {
    noteSent(command);
  }
  if (m_sink) {
    m_sink(command);
  }
}

void ParameterForm::noteSent(const QJsonObject& command) {
  qDebug().noquote() << QStringLiteral("%1 sent: %2").arg(m_logName, forms::compact(command));
  nameSent(command);
}

void ParameterForm::nameSent(const QJsonObject& command) {
  // What a refusal names: "Width = 9", as the Configuration bar says it.
  const QJsonObject values = command.value(QStringLiteral("values")).toObject();
  if (values.size() > 1) {
    m_sentWhat.clear(); // several at once: "The changes are refused"
  } else if (!values.isEmpty()) {
    const QString name = values.begin().key();
    const QJsonValue value = values.begin().value();
    const forms::Field* field = m_form.field(name);
    const QString label = field != nullptr ? field->shownLabel() : name;
    QString shown;
    if (value.isString()) {
      shown = value.toString();
    } else if (value.isBool()) {
      shown = value.toBool() ? tr("on") : tr("off");
    } else if (value.isDouble()) {
      shown = forms::numberText(value.toDouble());
    }
    m_sentWhat = shown.isEmpty() ? label : QStringLiteral("%1 = %2").arg(label, shown);
  } else {
    m_sentWhat = command.value(QStringLiteral("name")).toString();
  }
  clearNotice();
}

void ParameterForm::showResult(const QJsonObject& result) {
  if (const std::optional<configurations::Refusal> refused =
          configurations::readRefusal(result.value(QStringLiteral("refused")))) {
    showNotice(m_sentWhat.isEmpty() ? tr("The changes are refused: %1").arg(refused->describe())
                                    : tr("%1 is refused: %2").arg(m_sentWhat, refused->describe()),
               forms::kError);
    return;
  }
  showNotice(configurations::movesNotice(configurations::readMoves(result.value(QStringLiteral("moves")))),
             forms::kInformation);
}

void ParameterForm::showRefusal(const QString& refusal) { showNotice(refusal, forms::kError); }

void ParameterForm::clearNotice() { showNotice(QString(), forms::kInformation); }

QString ParameterForm::noticeText() const { return m_notice->text(); }

QString ParameterForm::warningText() const { return m_loggedWarnings; }

void ParameterForm::showNotice(const QString& text, int level) {
  m_notice->setText(text);
  if (level == forms::kError) {
    setErrorStyleSheet(m_notice);
  } else {
    // An automatic adjustment is information (docs/ui-conventions.md,
    // Configurations): the secondary text.
    setRoleStyleSheet(m_notice, ColorRole::InfoText);
  }
  m_notice->setVisible(!text.isEmpty());
  if (text != m_loggedNotice) {
    m_loggedNotice = text;
    if (!text.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 notice: %2").arg(m_logName, logname::text(text));
    }
  }
}

QWidget* ParameterForm::control(const QString& name) const {
  FieldRow* row = m_fieldRows.value(name);
  return row != nullptr ? row->control() : nullptr;
}

QWidget* ParameterForm::fieldRow(const QString& name) const { return m_fieldRows.value(name); }

QWidget* ParameterForm::resetButton(const QString& name) const {
  FieldRow* row = m_fieldRows.value(name);
  return row != nullptr ? row->reset() : nullptr;
}

QWidget* ParameterForm::helpMark(const QString& name) const {
  FieldRow* row = m_fieldRows.value(name);
  return row != nullptr ? row->help() : nullptr;
}

namespace {
void collectFocus(const QHash<QString, FieldRow*>& rows, const QVector<forms::Field>& fields,
                  const QVector<forms::Section>& sections, QList<QWidget*>& out) {
  for (const forms::Field& field : fields) {
    const FieldRow* row = rows.value(field.name);
    if (row == nullptr || !field.visible) {
      continue;
    }
    if (QWidget* control = row->control(); control != nullptr && control->focusPolicy() != Qt::NoFocus) {
      out << control;
    } else if (control != nullptr) {
      // The pictures' buttons.
      for (QAbstractButton* button : control->findChildren<QAbstractButton*>()) {
        out << button;
      }
    }
    if (row->fx() != nullptr && field.bindable) {
      out << row->fx();
    }
  }
  for (const forms::Section& section : sections) {
    if (section.visible) {
      collectFocus(rows, section.fields, section.sections, out);
    }
  }
}
} // namespace

QList<QWidget*> ParameterForm::focusOrder() const {
  QList<QWidget*> out;
  // The leading rows' controls first (addLeadingRow).
  for (const QLabel* label : m_ownerLabels) {
    if (QWidget* control = label->buddy(); control != nullptr && control->isVisibleTo(this)) {
      out << control;
    }
  }
  if (m_form.rowChoice() == forms::RowChoice::Preset || m_form.rowChoice() == forms::RowChoice::Row) {
    out << m_rows;
  }
  collectFocus(m_fieldRows, m_form.fields, m_form.sections, out);
  return out;
}

QLabel* ParameterForm::fieldLabel(const QString& name) const {
  FieldRow* row = m_fieldRows.value(name);
  return row != nullptr ? row->label() : nullptr;
}

QWidget* ParameterForm::bindButton(const QString& name) const {
  FieldRow* row = m_fieldRows.value(name);
  return row != nullptr ? row->fx() : nullptr;
}

QWidget* ParameterForm::section(const QString& group) const { return m_sections.value(group); }

void ParameterForm::logPlaces(const QWidget* origin) {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  const QWidget* frame = origin != nullptr ? origin : window();
  const QPoint zero = frame->mapToGlobal(QPoint(0, 0));
  const auto at = [&zero](const QWidget* widget) {
    const QPoint point = widget->mapToGlobal(widget->rect().center()) - zero;
    return QStringLiteral("%1,%2").arg(point.x()).arg(point.y());
  };
  // A slider's handle, where a drag starts.
  const auto handleAt = [&zero](const QSlider* slider) {
    const QPoint point = slider->mapToGlobal(forms::sliderHandleRect(slider).center()) - zero;
    return QStringLiteral("%1,%2").arg(point.x()).arg(point.y());
  };
  QStringList lines;
  QStringList groups = m_sections.keys();
  groups.sort();
  for (const QString& group : std::as_const(groups)) {
    const SectionBox* box = m_sections.value(group);
    if (box->isVisibleTo(this) && box->toggleButton()->isVisibleTo(this)) {
      lines << QStringLiteral("%1 section %2 at %3").arg(m_logName, group, at(box->toggleButton()));
    }
  }
  QStringList names = m_fieldRows.keys();
  names.sort();
  for (const QString& name : std::as_const(names)) {
    const FieldRow* row = m_fieldRows.value(name);
    if (row->control() == nullptr || !row->control()->isVisibleTo(this)) {
      continue;
    }
    lines << QStringLiteral("%1 %2 at %3").arg(m_logName, name, at(row->control()));
    if (row->reset()->isVisibleTo(this)) {
      lines << QStringLiteral("%1 %2 reset at %3").arg(m_logName, name, at(row->reset()));
    }
    if (row->fx() != nullptr && row->fx()->isVisibleTo(this)) {
      lines << QStringLiteral("%1 %2 fx at %3").arg(m_logName, name, at(row->fx()));
    }
    if (const QSlider* slider = row->slider(); slider != nullptr && slider->isVisibleTo(this)) {
      lines << QStringLiteral("%1 %2 slider handle at %3").arg(m_logName, name, handleAt(slider));
    }
  }
  if (m_rowLine->isVisibleTo(this)) {
    lines << QStringLiteral("%1 row at %2").arg(m_logName, at(m_rows));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
