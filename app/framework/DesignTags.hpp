// SPDX-License-Identifier: MIT
#pragma once

// The open designs' tag colors (mitcad#3634, GitHub mitcad/Mitcad#1232,
// app/COMMANDS.md "Panel layouts and design tags"): each open design takes
// one of the eight DesignTag roles (framework/Theme.hpp), the first no other
// open design has, cycling when more are open; its document tab and its
// floating panels show it as a dot beside the design's name. Tab Color in a
// design tab's menu chooses another tag by its name or any color (an
// override), and Automatic the design's own tag again. A saved design keeps
// its override in this computer's settings ("designTabColors/<key>").
//
// The docks of a design carry its tag for their title rows (PanelTitleBar),
// and the Parameters window's row its own (DesignCueRow, mitcad#6769), as
// dynamic properties: kDesignNameProperty (the design's name),
// kDesignTagProperty (its tag's index, -1 for none) and
// kDesignColorProperty (an override's QColor, invalid for none).

#include <QColor>
#include <QList>
#include <QString>

class QPalette;
class QPainter;
class QPixmap;
class QPointF;
class QSettings;

namespace mitcad {

inline constexpr int kDesignTagCount = 8;
inline constexpr const char* kDesignNameProperty = "mitcadDesignName";
inline constexpr const char* kDesignTagProperty = "mitcadDesignTag";
inline constexpr const char* kDesignColorProperty = "mitcadDesignColor";

// A tag's color (its index cycling) on a light (`dark` false) or a dark
// surface, and on the palette it is drawn on.
QColor designTagColor(int index, bool dark);
QColor designTagColor(int index, const QPalette& palette);
// A tag's name as Tab Color lists it ("Teal", "Orange", …), translated, and
// as the logs write it ("teal", "sea green", …), never translated.
QString designTagName(int index);
QString designTagLogName(int index);

// The tag a new design takes: the first index none of `taken` has, else the
// one the fewest of them have (the first of those).
int nextDesignTag(const QList<int>& taken);

// What a design's dot shows: its override where valid (a tag chosen by its
// name is kept as the tag's light value and shown in `palette`'s value),
// else its tag's color on `palette`; invalid when it has neither.
QColor designDotColor(int tag, const QColor& override, const QPalette& palette);
// The words a log line gives a design's dot: the tag's log name, or
// "custom #rrggbb" for an override, or "none".
QString designDotDescription(int tag, const QColor& override);

// A dot of `color` with its center at `center`, `diameter` pixels across;
// with a ring of `ring` when that is valid (on the chosen tab's accent).
void paintDesignDot(QPainter& painter, const QPointF& center, qreal diameter, const QColor& color,
                    const QColor& ring = QColor());
// The dot as a small picture `side` pixels square, for a tab's icon.
QPixmap designDotPixmap(const QColor& color, int side, qreal devicePixelRatio);

// A saved design's key in this computer's settings: a digest of its file's
// canonical path (the path's case folded on Windows), so that the same file
// reached another way is the same design; empty for an empty path.
QString designSettingsKey(const QString& path);

// A saved design's color override in this computer's settings, by its
// file's path; an invalid color for none. Saving an invalid color forgets it.
QColor savedDesignTabColor(const QSettings& settings, const QString& path);
void saveDesignTabColor(QSettings& settings, const QString& path, const QColor& color);

// A title naming its design (mitcad#4330): its own title, the separator
// " — " and the design's name ("Projects — Bracket"); its own title alone
// when the name is empty. A frameless floated panel's title row uses it.
QString designCueTitle(const QString& title, const QString& design);

} // namespace mitcad
