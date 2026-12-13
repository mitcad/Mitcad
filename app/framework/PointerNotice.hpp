// SPDX-License-Identifier: MIT
#pragma once

// Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576;
// docs/ui-conventions.md "The message band", "Warnings at the pointer"):
// an opt-in way to see a warning, or an action refused while a command or a
// sketch is open, beside the pointer that asked for it, for a while,
// instead of only in the message band or the Docked status line, which may
// be on another display.
//
// - The preference (Preferences › Display › Warnings at cursor, Show for,
//   Position of warning), kept in the application's settings under
//   `view/pointerWarnings/`: off by default, 1000 ms, Auto.
// - placePointerNotice: where the notice goes, as close to the pointer as
//   it can without covering the pointer (Close), and without covering the
//   place the action was asked for either, such as the Browser row or the
//   timeline item (Auto); always within the display's usable area; none
//   without room.
// - The pointer's origin (PointerOrigin): where the pointer was when the
//   action was asked for, captured before it runs by an application event
//   filter (installPointerOriginTracker), with the row or item under it;
//   a menu's entry counts from the click that opened the menu.
// - PointerNotice: the notice itself, a small themed window that takes
//   neither the focus nor clicks and closes on its own.

#include <optional>

#include <QFrame>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QSize>
#include <QString>
#include <QTimer>

#include "NoticeLevel.hpp"

class QLabel;

namespace mitcad {

// Position of warning: Close (as close to the pointer as possible) or Auto
// (close, and clear of where the action was asked for). A choice rather
// than a check box, so that other places can be added later.
enum class PointerNoticePlace { Close, Auto };

// The ids saved for the choices: "close", "auto".
QString pointerNoticePlaceId(PointerNoticePlace place);
std::optional<PointerNoticePlace> pointerNoticePlaceFromId(const QString& id);

// The preference's values.
struct PointerWarnings {
  static constexpr int kDefaultMs = 1000;
  static constexpr int kMinMs = 1;
  static constexpr int kMaxMs = 60000;

  bool on = false;
  int ms = kDefaultMs; // how long the notice shows, in milliseconds
  PointerNoticePlace place = PointerNoticePlace::Auto;

  bool operator==(const PointerWarnings& other) const {
    return on == other.on && ms == other.ms && place == other.place;
  }
  bool operator!=(const PointerWarnings& other) const { return !(*this == other); }
  // For the log: "on, 1000 ms, auto".
  QString describe() const;
};

// The saved choice (QSettings of the application): the defaults when none
// is kept; a duration out of range is brought into it.
PointerWarnings savedPointerWarnings();
// Saves the choice; false when it was already so.
bool savePointerWarnings(const PointerWarnings& warnings);

// The square the pointer covers around its hot spot: an arrow reaches down
// and right of it, a cross around it.
QRect pointerCursorBox(const QPoint& pointer);

// Auto's protected region: the target the action was asked for (a row, an
// item; invalid for none) with a margin, and a zone around the point where
// it was asked for.
QRect pointerProtectedZone(const QPoint& pointer, const QRect& target);

// Where a notice of `size` goes for the pointer at `pointer` (global
// coordinates, as the rectangles): beside `cursor` (pointerCursorBox), and
// with Auto also clear of `zone` (pointerProtectedZone), the nearest such
// place to the pointer, entirely within `available` (the display's usable
// area). The candidates in their order of preference for the same
// distance: above, below, right, left. None when no place fits.
std::optional<QRect> placePointerNotice(const QSize& size, const QPoint& pointer, const QRect& cursor,
                                        const QRect& zone, const QRect& available, PointerNoticePlace place);

// Where an action was asked for: the pointer (global), the row or item
// under it then (global; invalid for none), and the widget it was over.
struct PointerOrigin {
  QPoint pointer;
  QRect target;
  QPointer<QWidget> widget;
};

// Installs, once, the application event filter that captures the pointer's
// origin on each press and context menu (outside menus).
void installPointerOriginTracker();

// The origin of what is posted now in `window` (a main window): the last
// press or context menu in it or in one of its own windows (a floating
// panel, a detached Timeline), when that or the release of a menu's entry
// was a moment ago; else the pointer where it is now, when it is over one
// of them and the application is active. None otherwise: the notice then
// shows only where it always does.
std::optional<PointerOrigin> pointerOrigin(const QWidget* window);

// Whether `widget` is `window` or within it, a window of its own (a
// floating panel, a detached Timeline, a menu) included.
bool belongsToWindow(const QWidget* widget, const QWidget* window);

// The notice beside the pointer: the level's icon, its word and the text as
// the message band shows them (noticeLevelText), on the level's fill in the
// app's theme, read out as an alert. A tool-tip window of its own that
// takes neither the focus nor clicks; it closes after the preference's
// time, or when the next one takes its place.
//
// Logged for the UI tests: `Pointer notice: <level> <text> at x,y wxh near
// px,py (<close|auto>, <ms> ms)` when it shows (its frame, the pointer),
// `Pointer notice place: protected x,y wxh` with Auto's region, `Pointer
// notice: none (<no origin|no room>) <level> <text>` when it does not and
// the band keeps the message, `Pointer notice: closed` when it goes.
class PointerNotice : public QFrame {
  Q_OBJECT

public:
  explicit PointerNotice(QWidget* owner);

  // Shows the message beside the origin's pointer; false (nothing shown)
  // when the display has no room for it there.
  bool present(const QString& text, NoticeLevel level, const PointerOrigin& origin,
               const PointerWarnings& warnings);
  void dismiss();

protected:
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  QLabel* m_icon = nullptr;
  QLabel* m_text = nullptr;
  QTimer m_timer;
  NoticeLevel m_level = NoticeLevel::Warning;
};

} // namespace mitcad
