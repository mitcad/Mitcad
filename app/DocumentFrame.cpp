// SPDX-License-Identifier: MIT
#include "DocumentFrame.hpp"
#include "MainWindow.hpp"
#include "OpenDesignsPopup.hpp"
#include "WindowManager.hpp"
#include "framework/DesignSwitch.hpp"
#include "framework/DesignTags.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Dialogs.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/FitToScreen.hpp"
#include "framework/GlassCard.hpp"
#include "framework/Icons.hpp"
#include "framework/InterfaceSize.hpp"
#include "framework/MenuBarReveal.hpp"
#include "framework/PlaceWatcher.hpp"
#include "framework/KeyPosition.hpp"
#include "framework/Theme.hpp"
#include "framework/TitleBar.hpp"
#include "framework/UiSizes.hpp"
#include "mcp/LogNames.hpp"

#include <QAbstractButton>
#include <QApplication>
#include <QCloseEvent>
#include <QDesktopServices>
#include <QCursor>
#include <QDrag>
#include <QDragEnterEvent>
#include <QtLogging>
#include <QDropEvent>
#include <QEvent>
#include <QEnterEvent>
#include <QFileInfo>
#include <QGuiApplication>
#include <QIcon>
#include <QKeyEvent>
#include <QLineEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPointF>
#include <QPointer>
#include <QSettings>
#include <QStackedWidget>
#include <QStyle>
#include <QStyleOptionTab>
#include <QTabBar>
#include <QTextCursor>
#include <QTimer>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>
#include <QWindow>
#include <algorithm>
#include <memory>

namespace mitcad {
namespace {
// A text field's text, caret and selection as they were before the shown
// design changed (mitcad#4641; keptFieldText, restoreFieldText).
struct KeptFieldText {
  QPointer<QWidget> field;
  QString text;
  int anchor = -1;
  int caret = -1;
};

// The field with the keyboard as it is now: a line edit or a text box of
// several lines (the chat panel's message field); none for other widgets.
KeptFieldText keptFieldText() {
  KeptFieldText kept;
  QWidget* focus = QApplication::focusWidget();
  if (auto* edit = qobject_cast<QLineEdit*>(focus)) {
    kept.field = edit;
    kept.text = edit->text();
    kept.caret = edit->cursorPosition();
    kept.anchor = !edit->hasSelectedText()                  ? kept.caret
                  : edit->selectionStart() == kept.caret ? edit->selectionEnd()
                                                         : edit->selectionStart();
  } else if (auto* lines = qobject_cast<QPlainTextEdit*>(focus)) {
    kept.field = lines;
    kept.text = lines->toPlainText();
    kept.caret = lines->textCursor().position();
    kept.anchor = lines->textCursor().anchor();
  }
  return kept;
}

// The field's caret and selection back where showing another design took
// the keyboard from it: its design hidden, Qt moves the keyboard on, and a
// line edit then drops its selection (QLineEdit::focusOutEvent) and a
// command's value field goes to its start (leaveValueField). They stay as
// when only the window loses the keyboard, so that the design shown again
// has the field as it was, whether by Next Design's key or by its tab.
// Not for a field that kept the keyboard, nor one whose text changed.
void restoreFieldText(const KeptFieldText& kept) {
  QWidget* field = kept.field.data();
  if (field == nullptr || field->hasFocus()) return;
  if (auto* edit = qobject_cast<QLineEdit*>(field)) {
    if (edit->text() != kept.text) return;
    const int caret = edit->cursorPosition();
    const int anchor = !edit->hasSelectedText()             ? caret
                       : edit->selectionStart() == caret ? edit->selectionEnd()
                                                         : edit->selectionStart();
    if (caret == kept.caret && anchor == kept.anchor) return;
    if (kept.anchor == kept.caret) {
      edit->deselect();
      edit->setCursorPosition(kept.caret);
    } else {
      edit->setSelection(kept.anchor, kept.caret - kept.anchor);
    }
  } else if (auto* lines = qobject_cast<QPlainTextEdit*>(field)) {
    if (lines->toPlainText() != kept.text) return;
    QTextCursor cursor = lines->textCursor();
    if (cursor.position() == kept.caret && cursor.anchor() == kept.anchor) return;
    cursor.setPosition(kept.anchor);
    cursor.setPosition(kept.caret, QTextCursor::KeepAnchor);
    lines->setTextCursor(cursor);
  }
}
} // namespace

namespace {
constexpr char kDocumentMime[] = "application/x-mitcad-document-window";

// The × of a design's tab in the top bar's row (mitcad#2426): the shared
// close mark (`dismiss`), on the shown design's accent block in the color
// for text on the accent, elsewhere in the outline's; a round tint under the
// pointer. The style's own close button drew its dark mark on the accent.
class RowTabClose final : public QAbstractButton {
public:
  explicit RowTabClose(QTabBar* bar) : QAbstractButton(bar), m_bar(bar) {
    setObjectName(QStringLiteral("documentTabClose"));
    setFocusPolicy(Qt::NoFocus);
    setAttribute(Qt::WA_Hover);
    // Named as the style's close button of a tab ("Close Tab"): never a bare
    // "Close", which is a command panel's button (the UI tests' `button
    // '^Close$'` takes a button without text by its accessible name).
    setToolTip(DocumentFrame::tr("Close the design"));
    setAccessibleName(DocumentFrame::tr("Close Tab"));
    resize(sizeHint());
    connect(this, &QAbstractButton::clicked, this, [this] {
      const int index = tabIndex();
      if (m_bar != nullptr && index >= 0) emit m_bar->tabCloseRequested(index);
    });
  }
  QSize sizeHint() const override {
    const int side = uiIconSize(18);
    return {side, side};
  }

protected:
  void paintEvent(QPaintEvent*) override {
    if (m_bar == nullptr) return;
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QPalette pal = m_bar->palette();
    const bool shown = tabIndex() == m_bar->currentIndex();
    const QColor onAccent = themeColor(ColorRole::AccentText, pal);
    if (underMouse() || isDown()) {
      QColor fill = shown ? onAccent : themeColor(ColorRole::Text, pal);
      fill.setAlpha(isDown() ? 70 : 40);
      painter.setPen(Qt::NoPen);
      painter.setBrush(fill);
      painter.drawEllipse(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5));
    }
    const int side = uiIconSize(14);
    const QRect mark((width() - side) / 2, (height() - side) / 2, side, side);
    QPixmap pixmap = themeIcon(QStringLiteral("dismiss")).pixmap(QSize(side, side), devicePixelRatioF());
    if (shown) {
      QPainter tint(&pixmap);
      tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
      tint.fillRect(QRectF(0, 0, pixmap.width(), pixmap.height()), onAccent);
    }
    painter.drawPixmap(mark, pixmap);
  }
  void enterEvent(QEnterEvent* event) override {
    QAbstractButton::enterEvent(event);
    update();
  }
  void leaveEvent(QEvent* event) override {
    QAbstractButton::leaveEvent(event);
    update();
  }

private:
  int tabIndex() const {
    if (m_bar == nullptr) return -1;
    for (int i = 0; i < m_bar->count(); ++i) {
      if (m_bar->tabButton(i, QTabBar::RightSide) == this) return i;
    }
    return -1;
  }
  QPointer<QTabBar> m_bar;
};

class DocumentTabs final : public QTabBar {
public:
  DocumentTabs(DocumentFrame& frame, WindowManager& manager) : m_frame(frame), m_manager(&manager) {
    setObjectName(QStringLiteral("documentTabs"));
    setMovable(true);
    setTabsClosable(true);
    setExpanding(false);
    setElideMode(Qt::ElideMiddle);
    setAcceptDrops(true);
    // The design's tag dot as the style's tab icon (mitcad#3634): small, so
    // that a tab grows by little more than the dot.
    setIconSize(uiIconSize(QSize(12, 12)));
  }
  // In a Floating title row (mitcad#1990): each design a flat tab on the
  // bar, its name (a • after it while edited) and its ×, the shown one on a
  // block of the accent, as the toolbar panel's shown tab (mitcad#2426: a
  // tint of the text read as little more than the hovered tab's fill),
  // without the style's base line; else the style's tabs in the frame's
  // own row.
  void setRowStyle(bool row) {
    if (row == m_rowStyle) return;
    m_rowStyle = row;
    setDrawBase(!row);
    // The row's × (RowTabClose) instead of the style's, and back.
    if (row) {
      for (int i = 0; i < count(); ++i) useRowClose(i);
    } else {
      useStyleClose();
    }
    // In the row the tabs share its room with the other controls: when it
    // is short they are narrowed to their names elided (minimumTabSizeHint)
    // rather than scrolled with arrows. Where even that does not fit, the
    // shown tab stays in sight and the first ones leave the bar; the ˅
    // after it lists every design (mitcad#4515). The style's own choice
    // again in the frame's row.
    if (row) {
      m_frameScrollButtons = usesScrollButtons();
    }
    setUsesScrollButtons(row ? false : m_frameScrollButtons);
    if (row) {
      // The tab under the pointer highlighted (paintEvent).
      setAttribute(Qt::WA_Hover);
      setMouseTracking(true);
    } else {
      setMinimumHeight(0);
      setMaximumHeight(QWIDGETSIZE_MAX);
    }
    // The tabs measured again by the style they now have (tabSizeHint
    // depends on it). updateGeometry alone left QTabBar's tabs and its size
    // hint as its last layout made them, in the other style, and the bar
    // went on asking for that width (mitcad#5570).
    retakeTabWidths();
    update();
  }
  // Every tab measured again and the bar's place told its new width
  // (mitcad#5570): QTabBar lays its tabs out again (setElideMode with the
  // mode it has refreshes them, at once when shown, else when it shows),
  // and the layout holding the bar asks for its width again
  // (updateGeometry), also while the bar is hidden. For whatever
  // tabSizeHint reads that QTabBar does not watch itself: the row style,
  // the theme.
  void retakeTabWidths() {
    setElideMode(elideMode());
    updateGeometry();
  }
  // Whether tab `index` shows its whole name (mitcad#5570, for the UI
  // tests): in the row as wide as it asks for and its name not elided, in
  // the frame's own row the name as the style shows it unchanged. Else
  // `detail` says how it is short ("tab 104 of 115 px, its name elided").
  bool nameWhole(int index, QString* detail) const {
    if (index < 0 || index >= count()) {
      if (detail != nullptr) *detail = QStringLiteral("no tab %1 of %2").arg(index).arg(count());
      return false;
    }
    const int width = tabRect(index).width();
    const int wanted = tabSizeHint(index).width();
    const bool elided = shownName(index) != tabText(index);
    const bool whole = !elided && (!m_rowStyle || width >= wanted);
    if (detail != nullptr) {
      *detail = QStringLiteral("tab %1 of %2 px in a bar %3 px wide, its name %4")
                    .arg(width)
                    .arg(wanted)
                    .arg(this->width())
                    .arg(elided ? QStringLiteral("elided") : QStringLiteral("whole"));
    }
    return whole;
  }
protected:
  QSize tabSizeHint(int index) const override {
    if (!m_rowStyle) return QTabBar::tabSizeHint(index);
    // The name, the room around it and the close button's; long names
    // elided in the middle at 240 px. The name as wide as in semibold, as
    // the shown design's is painted (paintEvent): measured in the regular
    // weight only, it was elided in its own tab where the semibold face is
    // wider ("Un…ed" in Segoe UI Variable, the Docked layout's font,
    // mitcad#2082), and a tab keeps its width when it is shown.
    // As high as the bar (TitleBar::hostDocumentTabs fixes its height to
    // the buttons' beside it), so that the name, the close button and the
    // block share the bar's centre line with Home, File, Undo and Redo.
    return QSize(std::min(nameRoom(index), 240) + closeRoom(index),
                 std::max(fontMetrics().height() + 10, minimumHeight()));
  }
  // How narrow a tab may be squeezed when the row is short. A short name
  // (whole at its full width) keeps that width while the long names,
  // narrowed to their least, leave it room in the bar: the long name gives
  // up the room and short names are not elided (mitcad#2060; QTabBar shared
  // the shortfall between the tabs, and "Untitled" lost 2 px beside a long
  // name that still had 76 px to give, in the Windows VM's 1028 px window).
  // Only when even that does not fit are short names narrowed too.
  QSize minimumTabSizeHint(int index) const override {
    if (!m_rowStyle) return QTabBar::minimumTabSizeHint(index);
    const QSize full = tabSizeHint(index);
    if (nameRoom(index) <= 240) {
      int least = 0;
      for (int i = 0; i < count(); ++i) {
        least += nameRoom(i) <= 240 ? tabSizeHint(i).width() : squeezedWidth(i);
      }
      if (least <= width()) return full;
    }
    return QSize(squeezedWidth(index), full.height());
  }
  // The name's width in the wider of its two weights and the room around
  // it; the close button's room beside it; the least width of a tab.
  int nameRoom(int index) const {
    return std::max(QFontMetrics(nameFont(false)).horizontalAdvance(tabText(index)),
                    QFontMetrics(nameFont(true)).horizontalAdvance(tabText(index))) +
           24 + nameLeft() - 12;
  }
  // The design's tag dot left of its name (mitcad#3634), in the room left
  // of the name and a few pixels more: its diameter, where the name starts
  // in its tab (12 without the dot) and the dot's color.
  static int dotDiameter() { return uiIconSize(7); }
  static int nameLeft() { return 6 + dotDiameter() + 5; }
  QColor dotColor(int index) const {
    const auto pages = m_frame.documents();
    const MainWindow* page = index >= 0 && index < pages.size() ? pages[index] : nullptr;
    return page != nullptr ? page->designDotColor(palette()) : QColor();
  }
  int closeRoom(int index) const {
    const QWidget* close = tabButton(index, QTabBar::RightSide);
    return close != nullptr ? close->sizeHint().width() + 6 : 0;
  }
  int squeezedWidth(int index) const {
    return std::min(std::min(nameRoom(index), 240) + closeRoom(index), 64 + closeRoom(index));
  }
  void leaveEvent(QEvent* event) override {
    QTabBar::leaveEvent(event);
    if (m_rowStyle) update();
  }
  // A theme changed: the tabs' dots take its colors (mitcad#3634). A
  // theme, font or style changed: the tabs are measured again in it and the
  // bar asks for their new width (mitcad#5570).
  void changeEvent(QEvent* event) override {
    QTabBar::changeEvent(event);
    if (event->type() == QEvent::PaletteChange) {
      for (MainWindow* page : m_frame.documents()) {
        if (page != nullptr) m_frame.documentCueChanged(page);
      }
    }
    switch (event->type()) {
    case QEvent::PaletteChange:
    case QEvent::FontChange:
    case QEvent::StyleChange:
    case QEvent::LayoutDirectionChange:
      retakeTabWidths();
      break;
    default:
      break;
    }
  }
  // Shown (the first design opened in the window, the bar moved into
  // another design's top bar): measured in the font and the theme it has
  // now, which may have come while it was hidden (mitcad#5570).
  void showEvent(QShowEvent* event) override {
    QTabBar::showEvent(event);
    retakeTabWidths();
  }
  // After every layout of the tabs, QTabBar's own ones too: when the tabs
  // together ask for another width than at the last layout, the bar's
  // place is told (updateGeometry), once this layout is done. QTabBar lays
  // its tabs out again on a resize without telling its layout, so a bar
  // given the width of an earlier layout kept it and squeezed its tab, and
  // a nine-letter name was elided in the top bar's tab while the row had
  // room for it (mitcad#5570). Summed from tabSizeHint rather than read
  // from sizeHint, which lays the tabs out again while they are dirty.
  void tabLayoutChange() override {
    QTabBar::tabLayoutChange();
    int wanted = 0;
    for (int i = 0; i < count(); ++i) {
      if (isTabVisible(i)) wanted += tabSizeHint(i).width();
    }
    if (wanted == m_laidWidth) return;
    m_laidWidth = wanted;
    if (m_geometryQueued) return;
    m_geometryQueued = true;
    QMetaObject::invokeMethod(
        this,
        [this] {
          m_geometryQueued = false;
          updateGeometry();
        },
        Qt::QueuedConnection);
  }
  void paintEvent(QPaintEvent* event) override {
    QStringList shown;
    if (!m_rowStyle) {
      QTabBar::paintEvent(event);
      // The names as the style drew them (QTabBar elides them in its
      // style option).
      for (int i = 0; i < count(); ++i) shown.append(shownName(i));
      logShownNames(shown);
      return;
    }
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QPalette pal = palette();
    QColor text = pal.color(QPalette::WindowText);
    QColor quiet = text;
    quiet.setAlpha(190);
    const int hovered = tabAt(mapFromGlobal(QCursor::pos()));
    for (int i = 0; i < count(); ++i) {
      const QRect tab = tabRect(i);
      const QRectF block = rowBlock(tab);
      const bool selected = i == currentIndex();
      if (selected || (i == hovered && isEnabled())) {
        // The shown design a flat block of the accent (the chosen tab of
        // docs/ui-conventions.md), no line round it; a hovered one on the
        // chrome's hover fill.
        painter.setPen(Qt::NoPen);
        painter.setBrush(selected ? accentColor(pal) : themeColor(ColorRole::HoverFill, pal));
        painter.drawRoundedRect(block, kControlRadius, kControlRadius);
      }
      // The design's tag dot (mitcad#3634) before its name; on the accent
      // with a ring in the color for text on it, so that it reads on the
      // block whatever its own color.
      paintDesignDot(painter, QPointF(tab.left() + 6 + dotDiameter() / 2.0, block.center().y()), dotDiameter(),
                     dotColor(i), selected ? themeColor(ColorRole::AccentText, pal) : QColor());
      // The name left of the close button, elided in the middle; on the
      // accent in the color for text on it.
      const QRect name = nameRect(i);
      painter.setFont(nameFont(selected));
      painter.setPen(selected ? themeColor(ColorRole::AccentText, pal) : quiet);
      const QString elided = shownName(i);
      painter.drawText(name, Qt::AlignVCenter | Qt::AlignLeft, elided);
      shown.append(elided);
    }
    logShownNames(shown);
  }
  // The names as shown, for the UI tests (mitcad#2060): logged when they
  // change, e.g. "Document tabs shown: 'Bracket' 'Untitled'".
  void logShownNames(const QStringList& shown) {
    if (shown == m_loggedNames) return;
    m_loggedNames = shown;
    QString line = QStringLiteral("Document tabs shown:");
    for (const QString& name : shown) line += QStringLiteral(" '%1'").arg(logname::design(name));
    qDebug().noquote() << line;
  }
  // A tab's name as it is drawn: in the row elided in the middle to the
  // room left of its close button, in the shown weight; else as the style
  // elides it in its option.
  QString shownName(int index) const {
    if (!m_rowStyle) {
      QStyleOptionTab option;
      initStyleOption(&option, index);
      return option.text;
    }
    return QFontMetrics(nameFont(index == currentIndex()))
        .elidedText(tabText(index), Qt::ElideMiddle, nameRect(index).width());
  }
  // Where a tab's name is painted in the row: left of its close button.
  QRect nameRect(int index) const {
    const QRect tab = tabRect(index);
    const QWidget* close = tabButton(index, QTabBar::RightSide);
    const int right = close != nullptr && !close->isHidden() ? close->geometry().left() - 4 : tab.right() - 10;
    const int left = tab.left() + nameLeft();
    return QRect(left, tab.top(), std::max(0, right - left), tab.height());
  }
  // A tab inserted in the row gets the row's × too; also once the tab bar
  // is done with it, should it add the style's button after this.
  void tabInserted(int index) override {
    QTabBar::tabInserted(index);
    if (!m_rowStyle) return;
    useRowClose(index);
    QTimer::singleShot(0, this, [this] {
      if (!m_rowStyle) return;
      for (int i = 0; i < count(); ++i) useRowClose(i);
    });
  }
  // The row's × at the right of a tab (where the row's name room expects
  // it, nameRect), the style's button gone from its side.
  void useRowClose(int index) {
    if (dynamic_cast<RowTabClose*>(tabButton(index, QTabBar::RightSide)) != nullptr) return;
    const auto side =
        static_cast<QTabBar::ButtonPosition>(style()->styleHint(QStyle::SH_TabBar_CloseButtonPosition, nullptr, this));
    for (const QTabBar::ButtonPosition at : {side, QTabBar::RightSide}) {
      if (QWidget* own = tabButton(index, at)) {
        setTabButton(index, at, nullptr);
        own->deleteLater();
      }
    }
    setTabButton(index, QTabBar::RightSide, new RowTabClose(this));
  }
  // The style's close buttons again (the frame's own row): the row's go,
  // the tab bar makes its own for every tab.
  void useStyleClose() {
    for (int i = 0; i < count(); ++i) {
      if (QWidget* mine = dynamic_cast<RowTabClose*>(tabButton(i, QTabBar::RightSide))) {
        setTabButton(i, QTabBar::RightSide, nullptr);
        mine->deleteLater();
      }
    }
    setTabsClosable(false);
    setTabsClosable(true);
  }
  // The shown design's name in semibold.
  QFont nameFont(bool selected) const {
    QFont font = this->font();
    font.setWeight(selected ? QFont::DemiBold : QFont::Normal);
    return font;
  }
public:
  // In the row the bar may be narrower than its tabs at their least
  // (mitcad#4515): QTabBar keeps the shown tab in sight, and the open
  // designs' ˅ after the bar keeps its room. Asking for the tabs' least
  // widths together (QTabBar's, allTabsLeastWidth) made that the row's
  // least width, and with many designs the ˅ went out of the row with the
  // first tabs. At least the shown tab narrowed.
  QSize minimumSizeHint() const override {
    const QSize all = QTabBar::minimumSizeHint();
    if (!m_rowStyle || count() == 0) return all;
    return QSize(std::min(all.width(), squeezedWidth(std::max(0, currentIndex()))), all.height());
  }
  int allTabsLeastWidth() const { return QTabBar::minimumSizeHint().width(); }
  // The tabs wholly in sight in the bar, with their × (mitcad#4515):
  // "Document tabs in sight: 3-20 of 20" ("none of 20").
  QString tabsInSight() const {
    int first = -1;
    int last = -1;
    for (int i = 0; i < count(); ++i) {
      if (rect().contains(tabRect(i))) {
        if (first < 0) first = i;
        last = i;
      }
    }
    if (first < 0) return QStringLiteral("Document tabs in sight: none of %1").arg(count());
    return QStringLiteral("Document tabs in sight: %1-%2 of %3").arg(first + 1).arg(last + 1).arg(count());
  }
  // The names as they are drawn, logged also where the bar is never
  // painted (Windows session 0, where paintEvent's line never came): from
  // DocumentFrame::logShownTab as the tabs change or move.
  void logNamesAsShown() {
    QStringList shown;
    for (int i = 0; i < count(); ++i) shown.append(shownName(i));
    logShownNames(shown);
  }
  // Every tab's place for the UI tests' clicks (mitcad#3411), in `host`'s
  // coordinates: its name's middle (left of its ×) and its ×'s, one line
  // each, by the tab's index from 0, never its name (the log goes into
  // feedback reports): "Document tab 1 at x,y" and "Document tab close 1
  // at x,y".
  QStringList tabPlaces(const QWidget* host) const {
    QStringList places;
    for (int i = 0; i < count(); ++i) {
      const QPoint name = mapTo(host, nameRect(i).center());
      places << QStringLiteral("Document tab %1 at %2,%3").arg(i).arg(name.x()).arg(name.y());
      const QWidget* close = tabButton(i, QTabBar::RightSide);
      if (close != nullptr && !close->isHidden()) {
        const QPoint at = close->mapTo(host, close->rect().center());
        places << QStringLiteral("Document tab close %1 at %2,%3").arg(i).arg(at.x()).arg(at.y());
      }
    }
    return places;
  }
  // The tabs in the row for the UI tests (mitcad#2082): each one's width,
  // the width it asks for, and whether its name is elided.
  QString rowWidths() const {
    if (!m_rowStyle) return {};
    QStringList tabs;
    for (int i = 0; i < count(); ++i) {
      const bool elided =
          QFontMetrics(nameFont(i == currentIndex())).horizontalAdvance(tabText(i)) > nameRect(i).width();
      tabs << QStringLiteral("%1 %2 of %3 elided %4")
                  .arg(logname::design(tabText(i)))
                  .arg(tabRect(i).width())
                  .arg(tabSizeHint(i).width())
                  .arg(elided ? QStringLiteral("yes") : QStringLiteral("no"));
    }
    return QStringLiteral("Title row tabs: bar %1; %2").arg(width()).arg(tabs.join(QStringLiteral("; ")));
  }
protected:
  // The shown or hovered tab's block in the row: as high as the row
  // buttons' hover fill (the icon and 10, less a pixel at each edge),
  // centred on the bar's centre line like them.
  QRectF rowBlock(const QRect& tab) const {
    const qreal high = std::min<qreal>(tab.height() - 2, uiIconSize(18) + 8);
    const qreal top = tab.top() + (tab.height() - high) / 2.0;
    return QRectF(tab.left() + 1.5, top, tab.width() - 3.0, high);
  }
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::KeyPress && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) m_dragCancelled = true;
    return QTabBar::eventFilter(watched, event);
  }
  void mousePressEvent(QMouseEvent* event) override {
    const int index = tabAt(event->position().toPoint());
    const auto pages = m_frame.documents();
    m_pressedDocument = index >= 0 && index < pages.size() ? pages[index] : nullptr;
    m_start = event->position().toPoint();
    const QPointer<MainWindow> pressed = m_pressedDocument;
    QTabBar::mousePressEvent(event);
    // A click on a design's tab shows that design, also when it was left
    // on the Start page (Home) while another design was shown
    // (mitcad#3041): the tab is current by now (QTabBar sets it on the
    // press, after tabBarClicked, when the old design is still the shown
    // one), and the design leaves its page in the same click. The shown
    // design's tab leaves it too: in the top bar's title row (mitcad#1990,
    // both layouts since mitcad#2082; the owner, 17.11.2026: the Start
    // page has no workspace panel to leave it by) and in the macOS Docked
    // tab row under the menu bar, which hides its toolbar over the page
    // while the tabs show (MainWindow::updateStartToolbar). Only the left
    // button: a right click opens the tab's menu, a middle click closes it.
    if (event->button() == Qt::LeftButton && pressed && DocumentFrame::containing(pressed) == &m_frame &&
        m_frame.activeDocument() == pressed) {
      pressed->leaveStartPageForDesign();
    }
  }
  void mouseReleaseEvent(QMouseEvent* event) override {
    if (event->button() == Qt::MiddleButton) {
      const int index = tabAt(event->position().toPoint());
      if (index >= 0) emit tabCloseRequested(index);
      event->accept();
      return;
    }
    m_pressedDocument.clear();
    QTabBar::mouseReleaseEvent(event);
  }
  void mouseMoveEvent(QMouseEvent* event) override {
    // Reordering remains QTabBar's ordinary drag. Crossing the bar's outer
    // margin starts a transferable drag that may end in another frame.
    if (m_pressedDocument && (event->buttons() & Qt::LeftButton) &&
        !rect().adjusted(-16, -16, 16, 16).contains(event->position().toPoint()) &&
        (event->position().toPoint() - m_start).manhattanLength() >= QApplication::startDragDistance()) {
      QPointer<MainWindow> document = m_pressedDocument;
      m_pressedDocument.clear();
      if (!m_manager || DocumentFrame::containing(document) != &m_frame) return;
      // End QTabBar's internal move before entering QDrag's nested loop.
      QMouseEvent release(QEvent::MouseButtonRelease, event->position(), event->globalPosition(),
                          Qt::LeftButton, Qt::NoButton, event->modifiers());
      QTabBar::mouseReleaseEvent(&release);
      auto* mime = new QMimeData;
      mime->setData(kDocumentMime, m_manager->handle(document).toUtf8());
      m_dragCancelled = false;
      QPointer<DocumentTabs> self = this;
      QPointer<DocumentFrame> frame = &m_frame;
      frame->setProperty("documentTabDragActive", true);
      frame->setAttribute(Qt::WA_DeleteOnClose, false);
      qApp->installEventFilter(this);
      // QDrag keeps its source for event routing, but the nested tracking
      // loop must not let that source's QObject parent delete a stack drag.
      auto drag = std::make_unique<QDrag>(this);
      drag->setParent(nullptr);
      drag->setMimeData(mime);
      const auto result = drag->exec(Qt::MoveAction);
      if (!self || !frame) return;
      qApp->removeEventFilter(self);
      frame->setProperty("documentTabDragActive", false);
      frame->setAttribute(Qt::WA_DeleteOnClose, !keptDocumentWindows());
      if (result == Qt::IgnoreAction && document && !self->m_dragCancelled && self->m_manager) {
        // Escape cancels; a release outside all tab bars detaches.
        if (!(QApplication::keyboardModifiers() & Qt::ControlModifier) &&
            !QApplication::mouseButtons().testFlag(Qt::LeftButton)) {
          frame->moveDocument(document);
        }
      }
      if (frame && (!self || !self->m_manager || frame->documents().isEmpty())) frame->retire();
      return;
    }
    QTabBar::mouseMoveEvent(event);
  }
  void dragEnterEvent(QDragEnterEvent* event) override {
    if (m_manager && m_manager->findByHandle(QString::fromUtf8(event->mimeData()->data(kDocumentMime)))) {
      event->setDropAction(Qt::MoveAction);
      event->accept();
    }
  }
  void dragMoveEvent(QDragMoveEvent* event) override {
    if (event->mimeData()->hasFormat(kDocumentMime)) event->acceptProposedAction();
  }
  void dropEvent(QDropEvent* event) override {
    if (!m_manager) return;
    auto* document = m_manager->findByHandle(QString::fromUtf8(event->mimeData()->data(kDocumentMime)));
    if (!document) return;
    if (auto* source = DocumentFrame::containing(document)) {
      source->moveDocument(document, &m_frame, tabAt(event->position().toPoint()));
      event->setDropAction(Qt::MoveAction);
      event->accept();
    }
  }
private:
  DocumentFrame& m_frame;
  QPointer<WindowManager> m_manager;
  QPoint m_start;
  QPointer<MainWindow> m_pressedDocument;
  bool m_dragCancelled = false;
  bool m_rowStyle = false;
  QStringList m_loggedNames; // logShownNames' last names
  bool m_frameScrollButtons = true; // the style's, kept while in a title row
  int m_laidWidth = -1;             // the tabs' width at their last layout (tabLayoutChange)
  bool m_geometryQueued = false;    // tabLayoutChange's updateGeometry waits for the event loop
};
}

DocumentFrame::DocumentFrame(WindowManager& manager)
    : m_manager(&manager), m_tabs(new DocumentTabs(*this, manager)), m_stack(new QStackedWidget) {
  // Frames are presentation siblings, but their event filters and manager
  // reference must end before QApplication outlives its document manager.
  connect(&manager, &QObject::destroyed, this, [this] {
    if (property("documentTabDragActive").toBool()) {
      QDrag::cancel();
      hide(); // the guarded drag continuation finishes deleting this frame
    } else if (keptDocumentWindows()) {
      // Hidden, not destroyed: the run ends before its native window would
      // be (mitcad#4344, endWithKeptDocumentWindows).
      retire();
    } else delete this;
  });
  setObjectName(QStringLiteral("documentFrame"));
  // A frame kept for reuse (mitcad#4344) is hidden by a close, not deleted.
  setAttribute(Qt::WA_DeleteOnClose, !keptDocumentWindows());
  auto* root = new QWidget;
  auto* layout = new QVBoxLayout(root);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(0);
  layout->addWidget(m_tabs);
  layout->addWidget(m_stack, 1);
  setCentralWidget(root);
  m_root = root;
  m_rootLayout = layout;
  // Its menu bar (with the tabs) hidden as the documents' own while
  // Preferences › Display › Show the menu bar is cleared (mitcad#1620).
  MenuBarReveal::instance().watch(menuBar());
  // Within the screen at a larger Interface size (mitcad#1495).
  resize(startWindowSize());
  connect(m_tabs.data(), &QTabBar::currentChanged, this, [this](int index) {
    // A field of the design that goes keeps its text, caret and selection
    // (mitcad#4641), for its tab, Next Design, the lists and the menus alike.
    const KeptFieldText kept = keptFieldText();
    m_stack->setCurrentIndex(index);
    updateActiveDocument();
    restoreFieldText(kept);
    logShownTab();
  });
  // A click on a design's tab leaves that design's Start page: in
  // DocumentTabs::mousePressEvent, once the tab is current (mitcad#3041).
  // Where the shown design's tab is, for the UI tests (ui_click_logged).
  new PlaceWatcher(m_tabs, [this] { logShownTab(); });
  connect(m_tabs.data(), &QTabBar::tabMoved, this, [this](int from, int to) {
    QWidget* page = m_stack->widget(from);
    m_stack->removeWidget(page);
    m_stack->insertWidget(to, page);
    m_stack->setCurrentIndex(m_tabs->currentIndex());
    updateActiveDocument();
  });
  // A tab's × (or a middle click) closes its design: the last one to the
  // Start page or by quitting, as Preferences › General says (mitcad#2142).
  connect(m_tabs.data(), &QTabBar::tabCloseRequested, this, [this](int index) {
    if (auto* document = qobject_cast<MainWindow*>(m_stack->widget(index)); document && m_manager) {
      qInfo().noquote() << QStringLiteral("Document tab closed: %1").arg(logname::design(m_tabs->tabText(index)));
      m_manager->closeDesign(document);
    }
  });
  m_tabs->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_tabs.data(), &QWidget::customContextMenuRequested, this, [this](const QPoint& point) {
    showTabMenu(m_tabs->tabAt(point), m_tabs->mapToGlobal(point));
  });
  connect(&manager, &WindowManager::windowRemoved, this, [this](MainWindow* document) {
    const auto before = m_pendingClose.size();
    m_pendingClose.removeIf([document](const auto& page) { return !page || page == document; });
    if (before != m_pendingClose.size()) scheduleClosing();
  });
  connect(&manager, &WindowManager::closeCancelled, this, [this](MainWindow* document) {
    if (m_pendingClose.contains(document)) m_pendingClose.clear();
  });
  qApp->installEventFilter(this);
  // The open designs' ˅ after the tabs in the title row (mitcad#4515): the
  // window's designs and the other windows', with a search
  // (openDesignsList); hosted with the tabs (placeTabs), shown while two or
  // more designs share the window. Its ˅ is the indicators' thin caret, not
  // the font's character (mitcad#5008).
  QToolButton* listButton = TitleBar::createRowCaretButton(root);
  m_listButton = listButton;
  listButton->setObjectName(QStringLiteral("documentTabsList"));
  listButton->setToolTip(tr("Open designs: every open design in a list, with a search"));
  listButton->setAccessibleName(tr("Open Designs"));
  listButton->hide();
  connect(listButton, &QToolButton::clicked, this, [this] { showOpenDesignsList(); });
  // A design closed while the list is open leaves it at once.
  connect(&manager, &WindowManager::windowRemoved, this, [this](MainWindow* document) {
    if (m_openList) m_openList->removeDesign(document);
  });
  // The switch's list once its key is held a moment (switchDesign).
  m_switchListTimer = new QTimer(this);
  m_switchListTimer->setSingleShot(true);
  connect(m_switchListTimer, &QTimer::timeout, this, [this] { showSwitchList(); });
  // Another window, or another application, activated ends a switch
  // without a change.
  connect(qApp, &QApplication::focusChanged, this, [this](QWidget*, QWidget* now) {
    if (!m_switching || now == nullptr) return;
    if (now->window() == m_switchList.data() || GlassCard::keyboardHost(now) == this) return;
    endSwitch(false);
  });
  connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    if (state != Qt::ApplicationActive && m_switching) endSwitch(false);
  });
  // While the switch's list is shown, a popup, Qt leaves the widgets'
  // active window as it was and focusChanged does not come: another MitCad
  // window that takes the keyboard then is seen by its system window
  // (mitcad#4641). This frame, its cards and the list keep the switch.
  connect(qApp, &QGuiApplication::focusWindowChanged, this, [this](QWindow* focus) {
    if (!m_switching || focus == nullptr) return;
    QWindow* top = focus;
    while (top->parent() != nullptr) top = top->parent();
    QWidget* activated = nullptr;
    for (QWidget* candidate : QApplication::topLevelWidgets()) {
      if (candidate->windowHandle() == top) {
        activated = candidate;
        break;
      }
    }
    if (activated == nullptr || activated == this || activated == m_switchList.data() ||
        GlassCard::keyboardHost(activated) == this) {
      return;
    }
    endSwitch(false);
  });
}

DocumentFrame::~DocumentFrame() {
  // The tab bar back from a design's title row (mitcad#1990), so that it
  // goes with the frame and not before it with that design.
  placeTabs(nullptr);
}

namespace {
// The frames kept hidden for the next document window (mitcad#4344).
QList<QPointer<DocumentFrame>>& keptFrames() {
  static QList<QPointer<DocumentFrame>> frames;
  return frames;
}
} // namespace

DocumentFrame* DocumentFrame::make(WindowManager& manager) {
  if (keptDocumentWindows()) {
    QList<QPointer<DocumentFrame>>& kept = keptFrames();
    kept.removeIf([](const QPointer<DocumentFrame>& frame) { return frame.isNull(); });
    for (qsizetype index = 0; index < kept.size(); ++index) {
      DocumentFrame* frame = kept.at(index).data();
      if (frame->m_manager != &manager || !frame->documents().isEmpty() || frame->isVisible() ||
          frame->property("documentTabDragActive").toBool()) {
        continue;
      }
      kept.removeAt(index);
      // As a new frame starts: not maximized, at the start size.
      frame->setWindowState(Qt::WindowNoState);
      frame->resize(startWindowSize());
      qInfo().noquote() << QStringLiteral("Document frame: a kept window used again (%1 kept)").arg(keptCount());
      return frame;
    }
  }
  return new DocumentFrame(manager);
}

int DocumentFrame::keptCount() {
  QList<QPointer<DocumentFrame>>& kept = keptFrames();
  kept.removeIf([](const QPointer<DocumentFrame>& frame) { return frame.isNull(); });
  return int(kept.size());
}

void DocumentFrame::retire() {
  if (!keptDocumentWindows()) {
    // The closed design, still its child, may wait for its menu
    // (mitcad#6568): the frame with it.
    deleteAfterMenus(this);
    return;
  }
  // Native Wayland with NVIDIA's EGL (mitcad#4344): destroying the frame's
  // EGL window crashed in the driver, so the frame stays, hidden, for the
  // next document window; the run ends without destroying it.
  hide();
  m_pendingClose.clear();
  if (!keptFrames().contains(this)) keptFrames().append(this);
  qInfo().noquote() << QStringLiteral("Document frame: kept hidden for reuse (%1 kept%2)")
                           .arg(keptCount())
                           .arg(m_manager ? QString() : QStringLiteral(", the run ends"));
}

void DocumentFrame::install(WindowManager& manager) {
  connect(&manager, &WindowManager::windowAdded, &manager,
          [](MainWindow* document, MainWindow*, bool separate) {
    document->setProperty("mitcadSeparateWindow", separate);
  });
#ifdef MITCAD_MAC_UI
  // Exercise the portable frame in a focused Qt test without changing the
  // macOS product default or introducing a user-facing alternate tab bar.
  if (qEnvironmentVariableIntValue("MITCAD_TEST_DOCUMENT_FRAMES") != 1 ||
      qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) return;
#endif
  connect(&manager, &WindowManager::windowAdded, &manager,
          [&manager](MainWindow* document, MainWindow* source, bool separate) {
    if (document->usesNativeUi()) return;
    DocumentFrame* frame = !separate ? containing(source) : nullptr;
    const bool tabs = QSettings().value(QStringLiteral("documents/openDesignsIn"), QStringLiteral("tabs")).toString() != QStringLiteral("windows");
    if (!tabs || separate) frame = nullptr;
    if (!frame) frame = make(manager);
    frame->addDocument(document);
  });
  connect(&manager, &WindowManager::windowRemoved, &manager, [](MainWindow* document) {
    if (auto* frame = containing(document)) {
#ifdef Q_OS_MACOS
      // The closed page's native actions can hide shared application menu
      // roles when Qt destroys them. Refresh the focused frame afterwards.
      connect(document, &QObject::destroyed, qApp, [] {
        if (auto* activeFrame = qobject_cast<DocumentFrame*>(QApplication::activeWindow())) {
          activeFrame->updateActiveDocument();
        }
      }, Qt::QueuedConnection);
#endif
      frame->removeDocument(document);
    }
  });
  manager.setPresenter([](MainWindow* document) {
    if (auto* frame = containing(document)) {
      frame->activateDocument(document);
      const bool shownBefore = frame->isVisible();
      frame->show();
      // Its frame within the screen once it is known (mitcad#1556).
      if (!shownBefore) capNewWindowToScreen(frame);
      frame->raise();
      frame->activateWindow();
      // The paint check and the screen check of the first show
      // (mitcad#3502, mitcad#2874), as MainWindow::present() makes them.
      if (!shownBefore) document->noteWindowShown();
    } else document->present();
  });
}

DocumentFrame* DocumentFrame::containing(MainWindow* document) {
  for (QWidget* parent = document ? document->parentWidget() : nullptr; parent; parent = parent->parentWidget()) {
    if (auto* frame = qobject_cast<DocumentFrame*>(parent)) return frame;
  }
  return nullptr;
}

QList<MainWindow*> DocumentFrame::documents() const {
  QList<MainWindow*> result;
  for (int index = 0; index < m_stack->count(); ++index) result.append(qobject_cast<MainWindow*>(m_stack->widget(index)));
  return result;
}
MainWindow* DocumentFrame::activeDocument() const { return qobject_cast<MainWindow*>(m_stack->currentWidget()); }

void DocumentFrame::addDocument(MainWindow* document, int index) {
  if (!document || m_stack->indexOf(document) >= 0) return;
  if (auto* frame = containing(document)) frame->removeDocument(document);
  // Disable the page's native menu bar before reparenting. On macOS Qt
  // otherwise attaches it to this frame, taking over the system menu bar.
  // Destroying it then leaves the frame without a registered native bar.
  document->menuBar()->setNativeMenuBar(false);
  document->setParent(m_stack, Qt::Widget);
  // updateChrome shows its own menu bar again while it is alone here.
  document->menuBar()->hide();
  index = index < 0 ? m_stack->count() : qBound(0, index, m_stack->count());
  m_stack->insertWidget(index, document);
  m_tabs->insertTab(index, QString());
  document->installEventFilter(this);
  connect(document, &QWidget::windowTitleChanged, this, [this, document] { updateDocument(document); });
  updateDocument(document);
  activateDocument(document);
}
void DocumentFrame::removeDocument(MainWindow* document) {
  const int index = m_stack->indexOf(document);
  if (index < 0) return;
  // Not in its title row when it goes (mitcad#1990).
  if (document->isAncestorOf(m_tabs)) placeTabs(nullptr);
  document->removeEventFilter(this);
  disconnect(document, nullptr, this, nullptr);
  document->setDocumentVisible(false);
  m_stack->removeWidget(document);
  // Out of the recently used order and of a switch's list at once
  // (mitcad#4515).
  m_recent.removeAll(QPointer<MainWindow>(document));
  if (m_switching) {
    const int at = int(m_switchOrder.indexOf(QPointer<MainWindow>(document)));
    if (at >= 0) {
      m_switchOrder.removeAt(at);
      if (m_switchSelected > at || m_switchSelected >= m_switchOrder.size()) --m_switchSelected;
    }
  }
  m_tabs->removeTab(index);
  if (m_active == document) m_active.clear();
  updateActiveDocument();
  if (m_switching) {
    if (m_switchOrder.size() < 2) {
      endSwitch(false);
    } else if (m_switchList) {
      m_switchList->setEntries(switchEntries(), m_switchSelected);
    }
  }
  if (!m_stack->count()) {
    hide();
    if (!property("documentTabDragActive").toBool()) retire();
  }
}
void DocumentFrame::activateDocument(MainWindow* document) {
  const int index = m_stack->indexOf(document);
  if (index < 0) return;
  m_tabs->setCurrentIndex(index);
  m_stack->setCurrentIndex(index);
  updateActiveDocument();
  QWidget* focus = QApplication::focusWidget();
  if (!focus || (focus != document && !document->isAncestorOf(focus))) document->viewerWidget()->setFocus(Qt::OtherFocusReason);
}
namespace {
// A design's name as its tab shows it, without the • of its changes: its
// file's name; a design without a file shows the name it was given (a
// version opened as a design of its own, an import opened as a new design,
// mitcad#2456), else "Untitled", as the window's title does; a Community
// publication opened read-only says so (mitcad#2978). Also its line in the
// open designs' list (mitcad#4515).
QString tabTitleOf(const MainWindow* document) {
  const QString path = document->documentFilePath();
  QString title = path.isEmpty() ? document->documentTitleName() : QFileInfo(path).completeBaseName();
  if (const QString community = document->communityTabTitle(); !community.isEmpty()) {
    title = community;
  }
  return title;
}
} // namespace

void DocumentFrame::updateDocument(MainWindow* document) {
  const int index = m_stack->indexOf(document);
  if (index < 0) return;
  // Timed (mitcad#4899): the design's modified mark comes here, inside its
  // "Timing title" line; the window's title has a line of its own below.
  ScopedTiming timing("frame tab");
  const QString path = document->documentFilePath();
  QString title = tabTitleOf(document);
  if (document->isWindowModified()) title += QStringLiteral(" •");
  m_tabs->setTabText(index, title);
  m_tabs->setTabToolTip(index, path);
  // Its tag dot (mitcad#3634): painted in the top bar's row, the tab's icon
  // in the frame's own row.
  const QColor dot = document->designDotColor(m_tabs->palette());
  m_tabs->setTabIcon(index, dot.isValid() ? QIcon(designDotPixmap(dot, uiIconSize(12), devicePixelRatioF())) : QIcon());
  logTabColors();
  timing.finish();
  if (document == activeDocument()) {
    followDocumentTitle(document);
  }
}
void DocumentFrame::followDocumentTitle(MainWindow* document) {
  // Only what changed goes to the window system: Qt passes the title to the
  // platform window again at every setWindowModified() call, which cost up
  // to 50 ms on a native Wayland session (mitcad#4322). Timed with what
  // went there (mitcad#4899): the part of the modified mark that the
  // window system takes.
  ScopedTiming timing("frame title");
  QStringList changed;
  if (windowTitle() != document->windowTitle()) {
    setWindowTitle(document->windowTitle());
    changed << QStringLiteral("title");
  }
  if (isWindowModified() != document->isWindowModified()) {
    setWindowModified(document->isWindowModified());
    changed << QStringLiteral("modified mark");
  }
  timing.setDetail(changed.isEmpty() ? QStringLiteral("unchanged") : changed.join(QStringLiteral(", ")));
}
void DocumentFrame::updateActiveDocument() {
  const QPointer<MainWindow> document = activeDocument();
  // Hiding a design may wait for its model, and the tab may change again in
  // that wait: all of it is done again for the newer choice then (mitcad#8175).
  const auto newer = [this, &document] { return activeDocument() != document.data(); };
  // The hidden ones first: a window that keeps one place for every design
  // (Parameters, mitcad#6043) comes where the hidden design's was
  // (mitcad#6691).
  const QList<MainWindow*> pages = documents();
  for (MainWindow* page : pages) {
    if (page != document && m_stack->indexOf(page) >= 0) page->setDocumentVisible(false);
    if (newer()) return updateActiveDocument();
  }
  if (document) document->setDocumentVisible(true);
  if (newer()) return updateActiveDocument();
  m_active = document;
  // The recently used order (mitcad#4515): the design shown first, by its
  // tab, the Window menu, the list, a switch, an open or a move here.
  if (document != nullptr && (m_recent.isEmpty() || m_recent.constFirst() != document)) {
    m_recent.removeAll(QPointer<MainWindow>());
    noteRecentlyShown(m_recent, QPointer<MainWindow>(document));
    logRecent();
  }
  menuBar()->clear();
  updateChrome();
  if (!document) return;
  for (QAction* action : document->menuBar()->actions()) menuBar()->addAction(action);
  followDocumentTitle(document);
  if (m_manager) m_manager->setActiveWindow(document);
}
void DocumentFrame::logShownTab() {
  if (!uiPlacesLogged()) {
    return;
  }
  const int index = m_tabs->currentIndex();
  if (index < 0 || !m_tabs->isVisible()) {
    return;
  }
  const QPoint at = m_tabs->mapTo(m_tabs->window(), m_tabs->tabRect(index).center());
  const QString line = QStringLiteral("Document tab shown at %1,%2").arg(at.x()).arg(at.y());
  if (line != m_loggedTab) {
    m_loggedTab = line;
    qDebug().noquote() << line;
  }
  // Every tab's place and its ×'s, as they change (mitcad#3411).
  const QStringList places = static_cast<const DocumentTabs*>(m_tabs.data())->tabPlaces(m_tabs->window());
  if (places != m_loggedTabPlaces) {
    m_loggedTabPlaces = places;
    for (const QString& place : places) qDebug().noquote() << place;
  }
  // Which tabs are wholly in sight (mitcad#4515): with many designs the
  // first ones leave the row's bar.
  if (m_tabs->width() > 0) {
    const QString inSight = static_cast<const DocumentTabs*>(m_tabs.data())->tabsInSight();
    if (inSight != m_loggedInSight) {
      m_loggedInSight = inSight;
      qDebug().noquote() << inSight;
    }
  }
  // The names and widths only once the row has given the bar the room its
  // tabs ask for at least: while the row is still laid out (the bar 0 wide
  // in the Docked top bar) every tab is squeezed and its name elided only
  // for that moment.
  if (m_tabs->width() < static_cast<const DocumentTabs*>(m_tabs.data())->allTabsLeastWidth()) {
    return;
  }
  static_cast<DocumentTabs*>(m_tabs.data())->logNamesAsShown();
  const QString widths = static_cast<const DocumentTabs*>(m_tabs.data())->rowWidths();
  if (!widths.isEmpty() && widths != m_loggedWidths) {
    m_loggedWidths = widths;
    qDebug().noquote() << widths;
  }
}
bool DocumentFrame::showsDocumentTabs(int documentCount) { return documentCount >= 2; }
bool DocumentFrame::documentTabNameWhole(int index, QString* detail) const {
  return static_cast<const DocumentTabs*>(m_tabs.data())->nameWhole(index, detail);
}
bool DocumentFrame::tabsInTitleRow() const {
  const MainWindow* shown = activeDocument();
  const TitleBar* row = shown ? shown->findChild<TitleBar*>() : nullptr;
  return row && row->isFloatingRow();
}
bool DocumentFrame::showsTabs() const {
  // No tab for a window on the Start page with no design open (mitcad#2142).
  if (m_stack->count() == 1) {
    const MainWindow* only = activeDocument();
    if (only != nullptr && !only->hasDesign()) return false;
  }
  return tabsInTitleRow() ? m_stack->count() >= 1 : showsDocumentTabs(int(m_stack->count()));
}
void DocumentFrame::documentShownChanged(MainWindow* document) {
  if (m_stack->indexOf(document) < 0) return;
  updateDocument(document);
  updateChrome();
}
void DocumentFrame::documentCueChanged(MainWindow* document) {
  if (m_stack->indexOf(document) < 0) return;
  updateDocument(document);
  m_tabs->update();
}
void DocumentFrame::logTabColors() {
  QStringList tabs;
  const auto pages = documents();
  for (int index = 0; index < pages.size(); ++index) {
    if (pages[index] == nullptr) continue;
    tabs << QStringLiteral("'%1' %2")
                .arg(logname::design(pages[index]->designCueName()), pages[index]->designDotDescription());
  }
  const QString line = QStringLiteral("Document tab colors: %1").arg(tabs.join(QStringLiteral(" | ")));
  if (line != m_loggedTabColors) {
    m_loggedTabColors = line;
    qInfo().noquote() << line;
  }
}
void DocumentFrame::placeTabs(MainWindow* host) {
  // Lent widgets the borrower deleted are skipped, never touched (the ˅
  // deleted with a design's title row ended MitCad at every shutdown
  // after a design window closed, mitcad#4584).
  auto* tabs = static_cast<DocumentTabs*>(m_tabs.data());
  if (host && tabs) {
    if (auto* row = host->findChild<TitleBar*>()) {
      tabs->setRowStyle(true);
      row->hostDocumentTabs(tabs, m_listButton.data());
      return;
    }
  }
  if (tabs) tabs->setRowStyle(false);
  if (m_root && tabs && tabs->parentWidget() != m_root) {
    m_tabs->hide();
    m_tabs->setParent(m_root);
    m_rootLayout->insertWidget(0, m_tabs);
  }
  // The ˅ is the title row's only (mitcad#4515).
  if (m_root && m_listButton != nullptr && m_listButton->parentWidget() != m_root) {
    m_listButton->hide();
    m_listButton->setParent(m_root);
  }
}
void DocumentFrame::updateChrome() {
  // With the tab bar the frame's menu bar follows the shown document above
  // the tabs; without it the one document keeps its own menu bar, so its
  // window coordinates are the frame's and its layout is unchanged. In a
  // Floating title row (mitcad#1990) the tabs are the shown document's,
  // and neither bar shows: the row's File, ? and ☰ have the menus.
  MainWindow* shown = activeDocument();
  const bool inRow = tabsInTitleRow();
  placeTabs(inRow ? shown : nullptr);
  const bool tabs = showsTabs();
  m_tabs->setVisible(tabs);
  // The open designs' ˅ after the tabs while two or more designs share the
  // window (mitcad#4515).
  if (m_listButton != nullptr) {
    m_listButton->setVisible(tabs && inRow && showsDocumentTabs(int(m_stack->count())));
  }
  // A document whose menus are its top bar's (the Floating layout of
  // Windows and Linux, mitcad#1990) has no menu bar row, neither its own
  // nor the frame's copy.
  const MenuBarReveal& reveal = MenuBarReveal::instance();
  const bool noBarRow = shown != nullptr && reveal.keepsHidden(shown->menuBar());
  menuBar()->setVisible(tabs && !inRow && !noBarRow);
  // The system menu bar holds the frame's menus (a native menu bar); the
  // document's in-window copy then follows the preference.
  const bool inWindow = !menuBar()->isNativeMenuBar() || windowMenuBarShown();
  for (MainWindow* page : documents()) {
    page->menuBar()->setVisible((!tabs || inRow) && page == shown && inWindow && !reveal.keepsHidden(page->menuBar()));
    // The Docked toolbar over the Start page follows the tabs (mitcad#2082).
    page->updateStartToolbar();
  }
}
namespace {
QString windowMenuBarKey() { return QStringLiteral("view/windowMenuBar"); }
} // namespace
bool DocumentFrame::windowMenuBarShown() {
#ifdef Q_OS_MACOS
  return QSettings().value(windowMenuBarKey(), false).toBool();
#else
  return true;
#endif
}
bool DocumentFrame::setWindowMenuBarShown(bool shown) {
  if (windowMenuBarShown() == shown) return false;
  QSettings().setValue(windowMenuBarKey(), shown);
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (auto* frame = qobject_cast<DocumentFrame*>(top)) frame->updateChrome();
  }
  return true;
}
void DocumentFrame::moveDocument(MainWindow* document, DocumentFrame* destination, int index) {
  if (!m_manager || !document || containing(document) != this) return;
  if (destination == this) {
    const int from = m_stack->indexOf(document);
    if (index >= 0 && index != from) m_tabs->moveTab(from, index);
    return;
  }
  if (!destination) {
    destination = make(*m_manager);
    destination->resize(size());
    destination->move(QCursor::pos());
  }
  removeDocument(document);
  destination->addDocument(document, index);
  destination->show();
  destination->raise();
  destination->activateWindow();
}
void DocumentFrame::closeDocuments(const QList<MainWindow*>& pages) {
  m_pendingClose.clear();
  for (MainWindow* page : pages) m_pendingClose.append(page);
  continueClosing();
}
void DocumentFrame::scheduleClosing() {
  if (m_closePosted || m_pendingClose.isEmpty()) return;
  m_closePosted = true;
  QTimer::singleShot(0, this, [this] { m_closePosted = false; continueClosing(); });
}
void DocumentFrame::continueClosing() {
  if (m_continuingClose || !m_manager) return;
  while (!m_pendingClose.isEmpty() &&
         (!m_pendingClose.front() || !m_manager->windows().contains(m_pendingClose.front()))) m_pendingClose.removeFirst();
  if (m_pendingClose.isEmpty()) return;
  const QPointer<MainWindow> document = m_pendingClose.front();
  QPointer<DocumentFrame> frame = this;
  m_continuingClose = true;
  const bool accepted = m_manager->closeWindow(document);
  if (!frame) return;
  m_continuingClose = false;
  if (accepted) {
    m_pendingClose.removeAll(document);
    scheduleClosing();
  }
  // A pending command/job resumes through windowRemoved; a declined save
  // or lock question clears this batch through closeCancelled.
}
void DocumentFrame::showTabMenu(int index, const QPoint& point) {
  auto* document = qobject_cast<MainWindow*>(m_stack->widget(index));
  if (!document) return;
  QPointer<MainWindow> guard = document;
  QPointer<DocumentFrame> frame = this;
  QMenu menu;
  QAction* close = menu.addAction(tr("Close"));
  QAction* others = menu.addAction(tr("Close Others"));
  QAction* all = menu.addAction(tr("Close All"));
  menu.addSeparator();
  QAction* folder = menu.addAction(tr("Show in Folder"));
  folder->setEnabled(!document->documentFilePath().isEmpty());
  QAction* detach = menu.addAction(tr("Move to New Window"));
  // Tab Color (mitcad#3634): the design's own tag, one of the tags by its
  // name, or any color; its floating panels follow. The design's name
  // stands beside the dot everywhere, so no choice depends on the color.
  menu.addSeparator();
  QMenu* colors = menu.addMenu(tr("Tab Color"));
  colors->setObjectName(QStringLiteral("documentTabColorMenu"));
  const QColor current = document->designTagOverride();
  QAction* automatic = colors->addAction(tr("Automatic"));
  automatic->setCheckable(true);
  automatic->setChecked(!current.isValid());
  automatic->setToolTip(tr("The color MitCad gave the design, one no other open design has"));
  colors->addSeparator();
  QList<QAction*> named;
  for (int tag = 0; tag < kDesignTagCount; ++tag) {
    const QColor color = designTagColor(tag, false);
    QAction* action = colors->addAction(
        QIcon(designDotPixmap(designTagColor(tag, m_tabs->palette()), uiIconSize(16), devicePixelRatioF())),
        designTagName(tag));
    action->setCheckable(true);
    action->setChecked(current.isValid() && current == color);
    action->setData(color);
    named << action;
  }
  colors->addSeparator();
  QAction* other = colors->addAction(tr("Other Color…"));
  QAction* chosen = execMenu(&menu, point);
  if (!frame || !guard) return;
  if (chosen == automatic) { guard->setDesignTagOverride(QColor()); return; }
  if (named.contains(chosen)) { guard->setDesignTagOverride(chosen->data().value<QColor>()); return; }
  if (chosen == other) {
    const QColor start = guard->designDotColor(m_tabs->palette());
    const QColor picked = dialogColor(start, this, tr("Tab Color"));
    if (picked.isValid() && guard) guard->setDesignTagOverride(picked);
    return;
  }
  if (chosen == close) { if (m_manager) m_manager->closeDesign(document); }
  else if (chosen == others) { auto pages = documents(); pages.removeAll(document); closeDocuments(pages); }
  else if (chosen == all) closeDocuments(documents());
  else if (chosen == folder) QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(document->documentFilePath()).absolutePath()));
  else if (chosen == detach) moveDocument(document);
}
void DocumentFrame::closeEvent(QCloseEvent* event) {
  if (documents().isEmpty()) {
    event->accept();
    if (keptDocumentWindows()) retire(); // hidden and kept, not deleted (mitcad#4344)
    return;
  }
  event->ignore();
  closeDocuments(documents());
}
bool DocumentFrame::eventFilter(QObject* watched, QEvent* event) {
  if (auto* document = qobject_cast<MainWindow*>(watched)) {
    if (event->type() == QEvent::ModifiedChange) updateDocument(document);
  }
  if (m_manager && event->type() == QEvent::WindowActivate && watched == this && activeDocument()) m_manager->setActiveWindow(activeDocument());
  const QEvent::Type type = event->type();
  if (type == QEvent::KeyPress || type == QEvent::KeyRelease) noteModifierKey(*static_cast<QKeyEvent*>(event));
  // A switch in progress takes its keys first, wherever they go: its list's,
  // or the field's that had the keyboard (mitcad#4515).
  if (m_switching && switchKey(event)) return true;
  if (m_switching && type == QEvent::MouseButtonPress) {
    // A click anywhere but on the switch's list ends it without a change;
    // the click goes on.
    auto* widget = qobject_cast<QWidget*>(watched);
    if (widget == nullptr || widget->window() != m_switchList.data()) endSwitch(false);
  }
  if (type == QEvent::KeyPress || type == QEvent::ShortcutOverride) {
    auto* widget = qobject_cast<QWidget*>(watched);
    auto* key = static_cast<QKeyEvent*>(event);
    const auto modifiers = key->modifiers();
    // Ctrl+W acts on the tabs only while they are shown: with one document
    // it is File › Close. It closes the design as its tab's × does
    // (WindowManager::closeDesign, mitcad#2142).
    if (showsDocumentTabs(int(m_stack->count())) && widget && widget->window() == this &&
        (modifiers & Qt::ControlModifier) && !(modifiers & (Qt::AltModifier | Qt::MetaModifier)) &&
        // Or a non-Latin layout's key at W's place (mitcad#5001).
        (key->key() == Qt::Key_W || keyAtPosition(*key) == Qt::Key_W)) {
      if (type == QEvent::KeyPress) {
        if (auto* document = activeDocument(); document && m_manager) m_manager->closeDesign(document);
      }
      event->accept();
      return true;
    }
    // Open Designs…, Next and Previous Design, Next and Previous Tab by
    // their keys (mitcad#4515): from the view, the Browser, panels and text
    // fields (the ShortcutOverride taken, so that a field does not keep
    // the key), and in a design lent to Edit in Place, whose commands are
    // off. A modal dialog's keys are its own (another window).
    if (widget != nullptr && GlassCard::keyboardHost(widget) == this) {
      const QString command = switchCommandFor(*key);
      if (!command.isEmpty()) {
        if (type == QEvent::KeyPress) runSwitchCommand(command, modifiers, key->spontaneous());
        event->accept();
        return true;
      }
    }
  }
  return QMainWindow::eventFilter(watched, event);
}

namespace {
const QString kOpenDesigns = QStringLiteral("window.open_designs");
const QString kNextDesign = QStringLiteral("window.next_design");
const QString kPreviousDesign = QStringLiteral("window.previous_design");
const QString kNextTab = QStringLiteral("window.next_tab");
const QString kPreviousTab = QStringLiteral("window.previous_tab");

// Ctrl and Alt as held by the keys the application saw (mitcad#4515): a
// switch started by a key of the UI tests' own events (not the system's)
// holds only while such a press of Ctrl or Alt came before it, as a real
// key's does; their "key ctrl+Tab" alone switches at once.
Qt::KeyboardModifiers& heldModifierKeys() {
  static Qt::KeyboardModifiers held;
  return held;
}

Qt::KeyboardModifier modifierOfKey(int key) {
  switch (key) {
  case Qt::Key_Control:
    return Qt::ControlModifier;
  case Qt::Key_Alt:
  case Qt::Key_AltGr:
    return Qt::AltModifier;
  case Qt::Key_Shift:
    return Qt::ShiftModifier;
  case Qt::Key_Meta:
    return Qt::MetaModifier;
  default:
    return Qt::NoModifier;
  }
}

QString designNames(const QList<QPointer<MainWindow>>& designs) {
  QStringList names;
  for (const QPointer<MainWindow>& design : designs) {
    if (design) names << QStringLiteral("'%1'").arg(logname::design(tabTitleOf(design)));
  }
  return names.join(QLatin1Char(' '));
}

int switchListDelay() {
  bool number = false;
  const int test = qEnvironmentVariableIntValue("MITCAD_TEST_DESIGN_SWITCH_LIST_MS", &number);
  return number && test >= 0 ? test : 150;
}

// The open designs' list's lines for `from`'s window (OpenDesignsPopup):
// its designs in tab order (in a window without a frame, `from` alone),
// then each other window's under its name; designs of the same name with
// their folders.
QList<OpenDesignEntry> openDesignsEntries(MainWindow* from) {
  QList<OpenDesignEntry> entries;
  DocumentFrame* frame = DocumentFrame::containing(from);
  const QList<MainWindow*> own = frame != nullptr ? frame->documents() : QList<MainWindow*>{from};
  const MainWindow* shown = frame != nullptr ? frame->activeDocument() : from;
  const auto entryOf = [](MainWindow* design, bool isShown) {
    OpenDesignEntry entry;
    entry.design = design;
    entry.name = tabTitleOf(design);
    entry.modified = design->isWindowModified();
    entry.shown = isShown;
    entry.dot = design->designDotColor(design->palette());
    return entry;
  };
  for (MainWindow* design : own) {
    // A window on the Start page with no design open names none.
    if (design != nullptr && design->hasDesign()) entries << entryOf(design, design == shown);
  }
  // The other windows, each under its name, in the order of their designs.
  QList<QWidget*> windows;
  QList<QList<MainWindow*>> groups;
  WindowManager* manager = WindowManager::instance();
  for (MainWindow* design : manager != nullptr ? manager->windows() : QList<MainWindow*>{}) {
    if (design == nullptr || own.contains(design) || !design->hasDesign()) continue;
    QWidget* window = DocumentFrame::containing(design);
    if (window == nullptr) window = design->window();
    qsizetype at = windows.indexOf(window);
    if (at < 0) {
      windows << window;
      groups << QList<MainWindow*>{};
      at = windows.size() - 1;
    }
    groups[at] << design;
  }
  for (qsizetype group = 0; group < windows.size(); ++group) {
    if (group == 0) {
      OpenDesignEntry separator;
      separator.kind = OpenDesignEntry::Kind::Separator;
      entries << separator;
    }
    OpenDesignEntry title;
    title.kind = OpenDesignEntry::Kind::Window;
    title.name = TitleBar::documentTitleOf(windows.at(group)->windowTitle());
    entries << title;
    auto* other = qobject_cast<DocumentFrame*>(windows.at(group));
    for (MainWindow* design : groups.at(group)) {
      entries << entryOf(design, other != nullptr ? other->activeDocument() == design : true);
    }
  }
  QStringList names;
  QStringList paths;
  for (const OpenDesignEntry& entry : entries) {
    names << (entry.kind == OpenDesignEntry::Kind::Design ? entry.name : QString());
    paths << (entry.design ? entry.design->documentFilePath() : QString());
  }
  // The separator's and the windows' lines have neither name nor file
  // here, and so no folder.
  const QStringList folders = sameNameFolders(names, paths);
  for (int index = 0; index < entries.size(); ++index) entries[index].folder = folders.value(index);
  return entries;
}
} // namespace

void DocumentFrame::noteModifierKey(const QKeyEvent& key) {
  const Qt::KeyboardModifier modifier = modifierOfKey(key.key());
  if (modifier == Qt::NoModifier || key.isAutoRepeat()) return;
  if (key.type() == QEvent::KeyPress) {
    heldModifierKeys() |= modifier;
  } else {
    heldModifierKeys() &= ~Qt::KeyboardModifiers(modifier);
  }
}

QString DocumentFrame::switchCommandFor(const QKeyEvent& key) const {
  const MainWindow* document = activeDocument();
  if (document == nullptr || modifierOfKey(key.key()) != Qt::NoModifier) return {};
  for (const QString& id : {kOpenDesigns, kNextDesign, kPreviousDesign, kNextTab, kPreviousTab}) {
    for (const QKeySequence& binding : document->installedCommandKeys(id)) {
      if (designSwitchKeyMatches(binding, key.key(), key.modifiers())) return id;
    }
  }
  // A non-Latin layout's key that is none of them: the Latin key at its
  // place (mitcad#5001).
  if (const int placed = keyAtPosition(key); placed != 0) {
    for (const QString& id : {kOpenDesigns, kNextDesign, kPreviousDesign, kNextTab, kPreviousTab}) {
      for (const QKeySequence& binding : document->installedCommandKeys(id)) {
        if (designSwitchKeyMatches(binding, placed, key.modifiers())) return id;
      }
    }
  }
  return {};
}

void DocumentFrame::runSwitchCommand(const QString& id, Qt::KeyboardModifiers modifiers, bool spontaneous) {
  if (id == kOpenDesigns) {
    showOpenDesignsList();
    return;
  }
  if (id == kNextTab || id == kPreviousTab) {
    stepTabs(id == kNextTab ? 1 : -1);
    return;
  }
  const int direction = id == kPreviousDesign ? -1 : 1;
  if (m_switching) {
    // The key again while held: the selection on (or back).
    moveSwitch(direction);
    return;
  }
  if (!designSwitchInRecentOrder()) {
    // In tab order (the 0.87 Ctrl+Tab): one tab on, wrapping, no list.
    stepTabs(direction);
    return;
  }
  Qt::Key hold = designSwitchHoldKey(modifiers);
  // A key of the UI tests' own events holds only after their press of the
  // modifier (heldModifierKeys).
  if (hold != Qt::Key_unknown && !spontaneous && !(heldModifierKeys() & modifierOfKey(hold))) hold = Qt::Key_unknown;
  startSwitch(direction, hold);
}

void DocumentFrame::stepTabs(int direction) {
  if (!showsDocumentTabs(int(m_stack->count())) || m_tabs->count() == 0) return;
  const int index = wrappedIndex(m_tabs->currentIndex(), direction, m_tabs->count());
  m_tabs->setCurrentIndex(index);
  if (const MainWindow* shown = activeDocument()) {
    qInfo().noquote() << QStringLiteral("Document tab stepped to '%1'").arg(logname::design(tabTitleOf(shown)));
  }
}

QList<MainWindow*> DocumentFrame::recentDocuments() const {
  QList<MainWindow*> recent;
  for (const QPointer<MainWindow>& design : m_recent) {
    if (design) recent << design.data();
  }
  return completedRecentOrder(recent, documents());
}

void DocumentFrame::logRecent() {
  QList<QPointer<MainWindow>> order;
  for (MainWindow* design : recentDocuments()) order << design;
  const QString line = QStringLiteral("Recently shown designs: %1").arg(designNames(order));
  if (line == m_loggedRecent) return;
  m_loggedRecent = line;
  qDebug().noquote() << line;
}

void DocumentFrame::showAsTabClick(MainWindow* document) {
  const int index = m_stack->indexOf(document);
  if (index < 0) return;
  // As DocumentTabs::mousePressEvent: the tab current (QTabBar brings it
  // into sight), then the design's Start page left (mitcad#3041).
  m_tabs->setCurrentIndex(index);
  if (activeDocument() == document) document->leaveStartPageForDesign();
}

void DocumentFrame::startSwitch(int direction, Qt::Key hold) {
  QList<MainWindow*> order = recentDocuments();
  if (MainWindow* shown = activeDocument()) noteRecentlyShown(order, shown);
  const int selected = switchStartIndex(int(order.size()), direction < 0);
  if (selected < 0) return; // one design: nothing to switch to
  if (hold == Qt::Key_unknown) {
    MainWindow* target = order.at(selected);
    qInfo().noquote() << QStringLiteral("Design switch at once: '%1'").arg(logname::design(tabTitleOf(target)));
    showAsTabClick(target);
    return;
  }
  m_switching = true;
  m_switchOrder.clear();
  for (MainWindow* design : order) m_switchOrder << design;
  m_switchSelected = selected;
  m_switchHold = hold;
  m_switchFocus = QApplication::focusWidget();
  qInfo().noquote() << QStringLiteral("Design switch started: %1; selected '%2'")
                           .arg(designNames(m_switchOrder), logname::design(tabTitleOf(order.at(selected))));
  m_switchListTimer->start(switchListDelay());
}

void DocumentFrame::moveSwitch(int step) {
  if (!m_switching || m_switchOrder.isEmpty()) return;
  m_switchSelected = wrappedIndex(m_switchSelected, step, int(m_switchOrder.size()));
  const QPointer<MainWindow> selected = m_switchOrder.value(m_switchSelected);
  qInfo().noquote() << QStringLiteral("Design switch selected: '%1'")
                           .arg(selected ? logname::design(tabTitleOf(selected)) : QString());
  if (m_switchList) m_switchList->selectEntry(m_switchSelected);
}

void DocumentFrame::endSwitch(bool commit) {
  if (!m_switching) return;
  m_switching = false;
  m_switchListTimer->stop();
  const QPointer<MainWindow> target = commit ? m_switchOrder.value(m_switchSelected) : QPointer<MainWindow>();
  m_switchOrder.clear();
  m_switchSelected = -1;
  m_switchHold = Qt::Key_unknown;
  const QPointer<QWidget> focus = m_switchFocus;
  m_switchFocus.clear();
  if (QPointer<OpenDesignsPopup> list = m_switchList) {
    m_switchList.clear();
    disconnect(list.data(), nullptr, this, nullptr);
    list->close();
  }
  if (commit && target && m_stack->indexOf(target) >= 0) {
    qInfo().noquote() << QStringLiteral("Design switch committed: '%1'").arg(logname::design(tabTitleOf(target)));
    showAsTabClick(target);
    return;
  }
  qInfo().noquote() << QStringLiteral("Design switch canceled");
  // The keyboard back where it was, a field's text and selection kept.
  if (focus && focus->isVisible() && QApplication::focusWidget() != focus) focus->setFocus(Qt::PopupFocusReason);
}

QList<OpenDesignEntry> DocumentFrame::switchEntries() const {
  QList<OpenDesignEntry> entries;
  const MainWindow* shown = activeDocument();
  for (const QPointer<MainWindow>& design : m_switchOrder) {
    OpenDesignEntry entry;
    entry.design = design;
    if (design) {
      entry.name = tabTitleOf(design);
      entry.modified = design->isWindowModified();
      entry.shown = design == shown;
      entry.dot = design->designDotColor(palette());
    }
    entries << entry;
  }
  return entries;
}

void DocumentFrame::showSwitchList() {
  if (!m_switching || m_switchList) return;
  auto* list = new OpenDesignsPopup(OpenDesignsPopup::Mode::Switch, this);
  m_switchList = list;
  list->setEntries(switchEntries(), m_switchSelected);
  // A click on a line shows that design at once; the later release of the
  // modifier does nothing.
  connect(list, &OpenDesignsPopup::chosen, this, [this](MainWindow* design) {
    if (!m_switching) return;
    m_switchSelected = int(m_switchOrder.indexOf(QPointer<MainWindow>(design)));
    m_switchList.clear();
    endSwitch(m_switchSelected >= 0);
  });
  connect(list, &OpenDesignsPopup::dismissed, this, [this] {
    m_switchList.clear();
    endSwitch(false);
  });
  list->popUp(this, QRect());
}

bool DocumentFrame::switchKey(QEvent* event) {
  const QEvent::Type type = event->type();
  if (type != QEvent::KeyPress && type != QEvent::ShortcutOverride && type != QEvent::KeyRelease) return false;
  auto* key = static_cast<QKeyEvent*>(event);
  const Qt::KeyboardModifier held = modifierOfKey(m_switchHold);
  if (type == QEvent::KeyRelease) {
    // The modifier let go shows the selected design; Shift never ends it.
    if (modifierOfKey(key->key()) == held && !key->isAutoRepeat()) endSwitch(true);
    return false;
  }
  // A modifier pressed on its own changes nothing.
  if (modifierOfKey(key->key()) != Qt::NoModifier) return false;
  // A key of the system's without the modifier: its release was not seen
  // (another window had the keyboard); the selection is shown and the key
  // goes on.
  if (type == QEvent::KeyPress && key->spontaneous() && !(key->modifiers() & held)) {
    endSwitch(true);
    return false;
  }
  int step = 0;
  bool commit = false;
  bool cancel = false;
  const MainWindow* document = activeDocument();
  const auto bound = [document, key](const QString& id) {
    if (document == nullptr) return false;
    for (const QKeySequence& binding : document->installedCommandKeys(id)) {
      if (designSwitchKeyMatches(binding, key->key(), key->modifiers())) return true;
    }
    return false;
  };
  // The command's key again moves on in its direction; Tab forward and
  // Shift+Tab back, the arrow keys too.
  if (bound(kNextDesign)) {
    step = 1;
  } else if (bound(kPreviousDesign)) {
    step = -1;
  } else {
    switch (key->key()) {
    case Qt::Key_Tab:
      step = key->modifiers() & Qt::ShiftModifier ? -1 : 1;
      break;
    case Qt::Key_Backtab:
      step = -1;
      break;
    case Qt::Key_Down:
    case Qt::Key_Right:
      step = 1;
      break;
    case Qt::Key_Up:
    case Qt::Key_Left:
      step = -1;
      break;
    case Qt::Key_Escape:
      cancel = true;
      break;
    case Qt::Key_Return:
    case Qt::Key_Enter:
      commit = true;
      break;
    default:
      break; // taken, without an effect, while the switch runs
    }
  }
  if (type == QEvent::ShortcutOverride) {
    event->accept();
    return true;
  }
  if (cancel) {
    endSwitch(false);
  } else if (commit) {
    endSwitch(true);
  } else if (step != 0) {
    moveSwitch(step);
  }
  return true;
}

void DocumentFrame::showOpenDesignsList() {
  if (m_openList) {
    m_openList->close();
    return;
  }
  auto* list = new OpenDesignsPopup(OpenDesignsPopup::Mode::List, this);
  m_openList = list;
  list->setEntries(openDesignsEntries(activeDocument()));
  connect(list, &OpenDesignsPopup::chosen, this, [this](MainWindow* design) { chooseFromList(design); });
  QRect anchor;
  if (m_listButton != nullptr && m_listButton->isVisible()) {
    anchor = QRect(m_listButton->mapToGlobal(QPoint(0, 0)), m_listButton->size());
  }
  list->popUp(this, anchor);
}

void DocumentFrame::chooseFromList(MainWindow* design) {
  if (design == nullptr) return;
  if (m_stack->indexOf(design) >= 0) {
    showAsTabClick(design);
  } else if (m_manager) {
    // Another window's design: that window forward with it shown.
    m_manager->present(design);
  }
}

void DocumentFrame::openDesignsList(MainWindow* from) {
  if (from == nullptr) return;
  if (DocumentFrame* frame = containing(from)) {
    frame->showOpenDesignsList();
    return;
  }
  // A window without a frame (macOS): its design and the other windows'.
  auto* list = new OpenDesignsPopup(OpenDesignsPopup::Mode::List, from);
  list->setEntries(openDesignsEntries(from));
  connect(list, &OpenDesignsPopup::chosen, from, [](MainWindow* design) {
    if (WindowManager* manager = WindowManager::instance()) manager->present(design);
  });
  list->popUp(from, QRect());
}

void DocumentFrame::switchDesign(MainWindow* from, int direction, Qt::KeyboardModifiers modifiers) {
  if (DocumentFrame* frame = containing(from)) {
    frame->runSwitchCommand(direction < 0 ? kPreviousDesign : kNextDesign, modifiers, true);
  }
}

void DocumentFrame::stepTab(MainWindow* from, int direction) {
  if (DocumentFrame* frame = containing(from)) frame->stepTabs(direction);
}
} // namespace mitcad
