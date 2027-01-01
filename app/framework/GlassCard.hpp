// SPDX-License-Identifier: MIT
#pragma once

#include <QMargins>
#include <QPixmap>
#include <QPointer>
#include <QRect>
#include <QRegion>
#include <QToolButton>
#include <QWidget>

#include "UiSizes.hpp"

class QHBoxLayout;
class QLabel;
class QPropertyAnimation;
class QSpacerItem;
class QVBoxLayout;

namespace mitcad {

class CardShadow;
class CardWidthGrip;

// A tool button without the style's bezel: transparent, with a rounded
// highlight on hover and press (the buttons in a card).
void setFlatCardButton(QToolButton* button);

// A small flat button of a card's header, with an icon of `iconSize` (the
// close mark 16, a header's other buttons 18); `tip` is its accessible name
// too. The caller gives it to GlassCard::addHeaderWidget.
QToolButton* cardHeaderButton(const QString& name, const QString& icon, int iconSize, const QString& tip);

// A capsule button for a card (Look At, Finish Sketch in the sketch palette):
// a rounded outline with a subtle fill, or, prominent, filled with the accent
// colour and white text like the title bar's. The default action (if any)
// gives the text, the click, the state and the tooltip. Palette-driven.
class CapsuleButton : public QToolButton {
public:
  explicit CapsuleButton(const QString& text, bool prominent = false, QWidget* parent = nullptr);
  // The accent's fill (the primary button) or the plain one, as a choice
  // changes which button is primary.
  void setProminent(bool prominent) {
    if (prominent != m_prominent) {
      m_prominent = prominent;
      update();
    }
  }
  bool prominent() const { return m_prominent; }

protected:
  void paintEvent(QPaintEvent* event) override;
  void changeEvent(QEvent* event) override;
  QSize sizeHint() const override;

private:
  bool m_prominent;
};

// A rounded card that floats over the 3D view (Floating chrome): the
// material (a translucent fill and a hairline border from the Theme
// helpers) is painted by the card, its shadow by a companion widget under it.
//
//   [v] Title ..................... [badge]     <- the header (optional)
//   content                                       <- any widget
//
// The header exists when the card has a title or is collapsible; the
// chevron collapses the card to its header (SF Symbol chevron.down /
// chevron.right on macOS, a drawn one elsewhere). Trailing header widgets
// (a badge button) are added with addHeaderWidget. Every card and bar has
// the corner radius kRadius (kCardRadius), at most half its height.
//
// The card is exactly its rounded rectangle: it takes mouse events there
// and nowhere else, so the 3D view under the shadow stays clickable. The
// shadow is a separate, mouse-transparent sibling that the card keeps
// under itself (stacking, geometry and visibility follow the card).
//
// With native glass (setWindowed, macOS 26+) the card is a window of its own
// and the system draws the material and the shadow: setBackdrop(External).
// Otherwise the material is all in paintMaterial() and paintShadow(); a
// subclass can override the two functions.
class GlassCard : public QWidget {
  Q_OBJECT

public:
  // Painted: the card draws its fill, border and shadow. External: something
  // behind the card provides the material; the card draws none of it.
  enum class Backdrop { Painted, External };

  static constexpr int kRadius = kCardRadius; // every card and bar (UiSizes.hpp)
  // The shadow's extent around the card (it is painted outside the card's
  // rectangle, on the companion widget).
  static constexpr int kShadowBlur = 16;
  static constexpr int kShadowOffset = 4;
  // The corner radius of the small boxes of a bare card (setBare): its
  // header's and the Browser's rows'.
  static constexpr int kBoxRadius = kControlRadius;

  explicit GlassCard(QWidget* parent = nullptr);
  ~GlassCard() override;

  void setTitle(const QString& title);
  QString title() const { return m_titleText; }
  void setCollapsible(bool collapsible);
  bool isCollapsible() const { return m_collapsible; }
  void setCollapsed(bool collapsed);
  bool isCollapsed() const { return m_collapsed; }
  // A widget at the right end of the header (the card owns it).
  void addHeaderWidget(QWidget* widget);
  // The widget below the header (the card owns it); `margins` is the room
  // around it. Its scroll areas paint no page of their own: the card's
  // material shows through them (a page set into one later must be made
  // see-through by its owner, after QScrollArea::setWidget).
  void setContent(QWidget* content, const QMargins& margins = QMargins(8, 4, 8, 8));
  QWidget* content() const { return m_content; }
  // The content taken out of the card, not deleted (mitcad#3663: the
  // Timeline moved into a window of its own and back with setContent); the
  // caller owns it, its parent still the card's until it is given another.
  // Null when the card has none.
  QWidget* takeContent();
  // The room around the content changed, the content kept (mitcad#2427: the
  // timeline's card as a bar or as a card of the left column).
  void setContentMargins(const QMargins& margins);
  QMargins contentMargins() const { return m_contentMargins; }

  // A capsule (the timeline, the status pill): a one-row bar. Its corners
  // are every card's (kRadius, at most half its height, mitcad#1990: one
  // radius for the cards and the bars).
  void setCapsule(bool capsule);
  // The room around a bottom bar's one row (the timeline, the Render
  // workspace's Shots bar; mitcad#1990: one bottom bar in every workspace).
  static QMargins barMargins() { return QMargins(16, 4, 16, 4); }
  qreal cornerRadius() const;

  void setBackdrop(Backdrop backdrop);
  Backdrop backdrop() const { return m_backdrop; }

  // Windowed: the card is its own frameless, translucent top-level window (a
  // tool window of the window it was parented to) with a native glass effect
  // behind its content (macOS 26+, platform/MacChrome.hpp), the only way to
  // have real glass over the 3D view, which Qt draws with OpenGL. The
  // backdrop is External then, the shadow the window's own. Call it after
  // the parent is set, before the card is shown. A windowed card keeps
  // where it belongs in its parent's coordinates (setSlot, slot) and moves
  // its window there; the window follows the parent window natively.
  void setWindowed(bool windowed);
  bool isWindowed() const { return m_windowed; }

  // Where the card is, in the coordinates of its parent widget (the same as
  // geometry() for a card that is not windowed). The native window may be
  // larger than requested because of its layout's minimum size; stacking
  // and hit testing must use that accepted size too.
  void setSlot(const QRect& slot);
  // While the card moves to its slot (animateNextSlot): the slot it ends in.
  QRect slot() const {
    return m_slotMoving ? m_slot : (m_windowed ? QRect(m_slot.topLeft(), size()) : geometry());
  }
  // The next change of the slot moves the card there over `ms` milliseconds
  // (its geometry animated, mitcad#2367: the tutorial pane's places) rather
  // than at once; 0 or less: at once. A slot set during the move retargets
  // it; slotMoveFinished comes when it ends.
  void animateNextSlot(int ms) { m_slotMoveMs = ms; }
  bool slotMoving() const { return m_slotMoving; }

  // Shown (or about to be, for a windowed card whose host window is not
  // shown yet) in the sense of !isHidden().
  bool isShown() const { return !m_suppressed && (m_windowed ? m_wanted : !isHidden()); }
  // Hidden whatever is asked meanwhile (mitcad#1008: the cards over the 3D
  // view while a drawing takes it); then shown or hidden as last asked.
  void setSuppressed(bool suppressed);
  bool isSuppressed() const { return m_suppressed; }
  // A windowed card follows its owning document page, including tab
  // changes inside a visible host window, and retains its requested state.
  void hostVisibilityChanged(bool hostVisible);
  void setVisible(bool visible) override;

  // The window that positions are relative to: the window of `widget`, or,
  // for a windowed card, the window of the card's parent. The positions that
  // the application logs for the UI tests are in its coordinates.
  static QWidget* hostWindow(const QWidget* widget);
  // The window whose keyboard `widget` shares: hostWindow(), or, for a
  // floated dock (the Docked layout's panel torn off, a window of its own),
  // the host window of the main window it belongs to, as Qt's own window
  // shortcuts count it (mitcad#2391). Not for positions: a floated dock's
  // are its own.
  static QWidget* keyboardHost(const QWidget* widget);
  // `point` of `widget` in the host window's coordinates (mapTo does not
  // reach through a card's window).
  static QPoint mapToHost(const QWidget* widget, const QPoint& point);

  // Bare (the Browser's Rows background, mitcad#419): no material and no
  // shadow behind the content, which paints boxes of its own; the header is
  // a small box of the material, as wide as its chevron, title and widgets
  // (which then follow the title). The card takes the mouse only in the
  // header's box and in the content's region (setContentRegion): a click,
  // drag or wheel anywhere else reaches what is under the card (the 3D
  // view), as beside a card. Not for a windowed card: its window's glass
  // would be behind all of it.
  void setBare(bool bare);
  bool isBare() const { return m_bare; }
  // Where the content takes the mouse while the card is bare, in the
  // content's coordinates.
  void setContentRegion(const QRegion& region);
  // The header's box while bare, in the card's coordinates (empty without
  // a header).
  QRect headerBox() const;
  // What the card covers of what is under it, in its parent's coordinates
  // (FloatingLayout's covered area for fitting and pick places): its slot,
  // or while bare the bounds of where it takes the mouse (its header's box
  // and the content's region; mitcad#1932: the Browser's rows, not the
  // card's whole rectangle).
  QRect coveredRect() const;

  // A width the user drags (mitcad#529, the Projects card): a grip along
  // the card's right edge, with the resize cursor; while it is dragged
  // widthDragged gives the width asked for (at least `minimum`), and
  // widthChosen once it is released. The layout sets the width
  // (FloatingLayout::setCardWidth). With Qt::LeftEdge (a card on the view's
  // right edge, the Chat card, mitcad#3197) the grip is along its left
  // edge: dragged left the card widens, dragged right it narrows, and the
  // layout keeps its right edge in place.
  void setWidthAdjustable(int minimum, Qt::Edge edge = Qt::RightEdge);
  // The grip taken away again (mitcad#1932: the Browser's card with the
  // Rows background, whose width follows its rows).
  void clearWidthAdjustable();
  bool isWidthAdjustable() const;
  // setWidthAdjustable's minimum while the grip is there, else 0: the
  // layout keeps the card at least this wide where the view has room.
  int adjustableMinimumWidth() const;
  // The grip's middle in the card's coordinates.
  QPoint widthGripCenter() const;

  // The height of the header alone.
  int headerHeight() const;
  // The height that fits `contentHeight` of content (header and margins
  // included); the collapsed height when collapsed.
  int heightForContent(int contentHeight) const;

signals:
  // The collapsed state or the header changed: the layout may re-anchor.
  void collapsedChanged(bool collapsed);
  // The width grip (setWidthAdjustable) dragged, and released.
  void widthDragged(int width);
  void widthChosen(int width);
  // A move to the slot (animateNextSlot) ended there.
  void slotMoveFinished();

protected:
  // The material inside `rect` (the card's rounded rectangle).
  virtual void paintMaterial(QPainter& painter, const QRectF& rect, qreal radius);
  virtual void paintShadow(QPainter& painter, const QRectF& cardRect, qreal radius);

  void paintEvent(QPaintEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void keyReleaseEvent(QKeyEvent* event) override;
  void changeEvent(QEvent* event) override;
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  friend class CardShadow;
  friend class CardWidthGrip;

  // The grip along the right (or left) edge, below the header's corner.
  void placeGrip();

  // Bare: the mask that leaves the mouse to what is under the card except
  // in the header's box and the content's region.
  void updateBareMask();
  bool headerWanted() const;
  void updateHeader();
  void updateChevron();
  void attachShadow();
  void syncNativeWindow();
  bool forwardKey(QKeyEvent* event);

  QString m_titleText;
  bool m_collapsible = false;
  bool m_collapsed = false;
  bool m_capsule = false;
  Backdrop m_backdrop = Backdrop::Painted;
  bool m_windowed = false;
  bool m_wanted = false; // windowed: shown() asked for
  bool m_suppressed = false; // setSuppressed
  bool m_shownAfter = false; // setSuppressed: shown again when it ends
  QRect m_slot;
  int m_slotMoveMs = 0;     // animateNextSlot
  bool m_slotMoving = false;
  QPropertyAnimation* m_slotMove = nullptr; // made on the first move

  QVBoxLayout* m_layout = nullptr;
  QWidget* m_header = nullptr;
  QHBoxLayout* m_headerLayout = nullptr;
  QToolButton* m_chevron = nullptr;
  QLabel* m_titleLabel = nullptr;
  QWidget* m_holder = nullptr;
  QVBoxLayout* m_holderLayout = nullptr;
  QWidget* m_content = nullptr;
  QMargins m_contentMargins = QMargins(8, 4, 8, 8);
  bool m_hasHeaderWidgets = false;
  bool m_bare = false;
  QRegion m_contentRegion;     // setContentRegion
  QSpacerItem* m_headerSpacer = nullptr; // bare: after the header's widgets
  // The shadow's pixmap, cached by size, radius, colour and pixel ratio.
  QPixmap m_shadowPixmap;
  quint64 m_shadowKey = 0;
  QPointer<CardShadow> m_shadow;
  QWidget* m_grip = nullptr; // setWidthAdjustable
  int m_minimumWidth = 0;
  Qt::Edge m_gripEdge = Qt::RightEdge; // setWidthAdjustable
};

} // namespace mitcad
