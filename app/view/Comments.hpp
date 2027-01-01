// SPDX-License-Identifier: MIT
#pragma once

// Comments (mitcad#1119, app/COMMANDS.md "Comments"): notes pinned to a
// feature, a face, an edge, a body, a sketch entity, a parameter or a point
// of the design, or to the whole design (mitcad#2010), which point an AI
// agent at the right place. The model
// keeps them (`add_comment` … `delete_comment`, the `comments` query,
// core/model-api/src/reference/app-and-agents.md "Comments"); this file is what the
// application makes of the query's answer: each comment's state, its pin's
// look, the Comments panel's filter, the UI tests' log lines, the target a
// pick in the view stands for, the two settings, and the pin's picture.
// Plain Qt Gui: the app's unit tests take this file alone (with
// framework/Selection and framework/Theme).

#include <array>
#include <optional>

#include <QColor>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVector>

class QPainter;

namespace mitcad {

struct SelectionItem;

// An image of a comment or a reply (mitcad#2011) as the `comments` query
// lists it; its bytes come from the `comment_attachment` query.
struct CommentImage {
  QString id;        // A1
  QString mediaType; // image/png or image/jpeg
  int width = 0;     // pixels
  int height = 0;
  qint64 bytes = 0;  // the file's size
  QString sha256;    // the file's SHA-256 (hex): names its bytes
  QString name;      // the file's name, no folders
};

// One comment as the `comments` query gives it.
struct CommentShown {
  struct Reply {
    QString author;
    QString text;
    QString created;
    QVector<CommentImage> images; // its images (mitcad#2011)
  };
  QString id;      // C3
  int number = 0;  // 3: the pin's and the row's number
  QString text;
  QString status;  // open, addressed, resolved
  bool orphaned = false; // its target no longer resolves: shown at its last place
  QString author;  // user, or an MCP client's name
  QString resolution; // what the agent did (address_comment); empty: none
  QString addressedBy; // who addressed it; empty: not addressed
  QVector<Reply> replies;
  QString created; // RFC 3339
  QString label;   // the target for people: "Body1 › face", "Extrude1", "width", "Point"
  QJsonObject target;
  QString component; // the component it is about as a whole (mitcad#8137); else empty
  // Where its pin goes, in the design's coordinates (mm); none for a
  // parameter or a target without a place.
  std::optional<std::array<double, 3>> place;
  // The same on every copy of a component placed more than once
  // (mitcad#8137); empty when `place` is the only one.
  QVector<std::array<double, 3>> places;
  // Its own images (mitcad#2011); its replies' are with them.
  QVector<CommentImage> images;
};

// An image of a comment by id: the comment's own or one of its replies';
// null when it has none of that id.
const CommentImage* commentImageById(const CommentShown& comment, const QString& id);

// "capture.png, 640 × 400": an image as the panel names it.
QString commentImageText(const CommentImage& image);

// The `comments` query's answer: the comments in the model's order and
// the number of open ones in the document.
struct CommentsShown {
  QVector<CommentShown> comments;
  int open = 0;
};

// The comments of the query's answer ({"comments": [...], "open": n});
// none from an empty or a malformed answer.
CommentsShown commentsOf(const QJsonObject& answer);

// Points of an answer (`places`: [[x, y, z], …]) in the design's
// coordinates.
QVector<std::array<double, 3>> placesOf(const QJsonValue& places);

// The number of an id ("C12": 12); 0 when it has none.
int commentNumber(const QString& id);

// A comment by id in a list; null when there is none.
const CommentShown* commentById(const QVector<CommentShown>& comments, const QString& id);

// How a comment's pin is drawn: an open one in full, an addressed one
// dimmed, an orphaned one (open or addressed) in the warning's look, a
// resolved one not at all; and a comment without a place has none either.
enum class CommentPinLook { Open, Addressed, Orphaned, Hidden };
CommentPinLook commentPinLook(const CommentShown& comment);
// "open", "dimmed", "warning", "hidden": the look as the UI tests' log names it.
QString commentPinLookName(CommentPinLook look);

// The Comments panel's filter: which statuses it lists. By default the
// open and the addressed ones, the work still to look at.
struct CommentFilter {
  bool open = true;
  bool addressed = true;
  bool resolved = false;
  bool shows(const CommentShown& comment) const;
  // "Open, Addressed" as the log names it; "none" when nothing is chosen.
  QString text() const;
};

// Whether an open comment waits for the user's answer (mitcad#2010): its
// latest reply is not the user's (an agent asked something back). Worked
// out from the replies; the model keeps no such field.
bool commentWaitingForYou(const CommentShown& comment);

// The status as the panel shows it: Open (or "Open, waiting for your
// answer"), Addressed, Resolved (with ", target gone" while its target is
// gone).
QString commentStatusText(const CommentShown& comment);

// A comment's or a reply's time (RFC 3339 UTC) in the local time zone as
// the locale writes a short date and time; the text as it is when it is
// no time.
QString commentTimeText(const QString& created);

// One part of a thread as the Comments panel's details pane and the reply
// dialog show it (mitcad#2010): a heading ("Reply 2 by claude-code,
// <time>") and the text whole, its lines kept.
struct CommentEntry {
  QString heading;
  QString text;
  // Its images (mitcad#2011), shown as thumbnails under the text.
  QVector<CommentImage> images;
};

// The comment itself (`reply` 0: "Comment 3 by user, <time>") or one of
// its replies (from 1); an empty entry for a reply it does not have.
CommentEntry commentEntry(const CommentShown& comment, int reply);

// What the details pane shows for a row: `summary` (what it is on and its
// status) and, for the comment's row (`reply` 0), the whole thread: the
// comment, its replies in order and the resolution; for a reply's row
// (from 1) that reply alone.
struct CommentDetails {
  QString summary;
  QVector<CommentEntry> entries;
};
CommentDetails commentDetails(const CommentShown& comment, int reply);

// What a reply (Reply…, Reopen) answers: the reply selected (from 1), or
// with the comment's row selected (0) its latest reply, else the comment
// (0).
int commentAnswered(const CommentShown& comment, int selectedReply);

// The comment on one line for the pin's and the row's tooltip: its number,
// the author and the text, what it is on, the agent's resolution and the
// replies, each on a line of its own.
QString commentTip(const CommentShown& comment);

// For the UI tests, one line per comment when they change: "Comment C1:
// open, user, Body1 › face: make this hole an M6 thread" (", orphaned"
// after the status while its target is gone), "Comment C1 image A1:
// capture.png, image/png, 640 x 400" for each of its images (mitcad#2011),
// "Comment C1 resolution: <text>" when it has one, "Comment C1 reply 1:
// <author>: <text>" for each reply with "Comment C1 reply 1 image A2: …"
// for each of the reply's images, and "Comment C1 pin: open at 15, 10, 10" (the look and the place
// with three decimals; "none" without a place). "Comments: none" without
// comments; the last line "Comments open: <n>".
QStringList commentLogLines(const CommentsShown& shown);

// The target a pick of the view (or a row of the browser and the
// timeline) stands for, as `add_comment` and `retarget_comment` take it:
// a face, an edge or a vertex of a body, a body, a sketch's curve or
// point, a sketch or another timeline feature, a construction plane, axis
// or point (the feature that makes it). With `atPoint`, a pick on a face
// or an edge that carries where the click hit it is a free point there,
// in the coordinates of the body's component (`component`, the component's
// uid; the root's, C0 or empty, is written empty) and following its
// occurrence. None with the reason in `why` for anything else (the
// origin's planes, axes and point, a component, a profile, empty space).
std::optional<QJsonObject> commentTargetOf(const SelectionItem& item, const QString& component, bool atPoint,
                                           QString* why = nullptr);

// Preferences › AI Assistants › Agents may resolve comments (the settings'
// "ai/agentsMayResolveComments", off unless set): whether an MCP client's
// resolve_comment is carried out (the MCP bridge reads it).
inline constexpr const char* kAgentsMayResolveCommentsKey = "ai/agentsMayResolveComments";
bool agentsMayResolveComments();
void saveAgentsMayResolveComments(bool on);

// Whether the view shows the comments' pins (View › Comment Pins and the
// navigation bar's button; the settings' "view/commentPins", on unless
// set). The viewer's own choice, not the design's.
inline constexpr const char* kCommentPinsShownKey = "view/commentPins";
bool commentPinsShown();
void saveCommentPinsShown(bool shown);

// The pin in view pixels (device independent): a round head with the
// number over a short stem whose tip is on the comment's place.
constexpr double kCommentPinRadius = 10.0; // the head's
constexpr double kCommentPinStem = 9.0;    // from the head's bottom to the tip
constexpr double kCommentPinHalo = 1.5;    // the background's tone around it

// The head's centre for a pin whose tip is at `tip`.
QPointF commentPinHead(const QPointF& tip);
// Where a click takes the pin: its head and its stem, a little wider.
QRectF commentPinArea(const QPointF& tip);
bool commentPinHit(const QPointF& tip, const QPointF& at);

// The head's fill and the number's color for a look on a light or a dark
// background, and the halo in the background's tone.
QColor commentPinFill(CommentPinLook look, bool darkBackground);
QColor commentPinInk(CommentPinLook look, bool darkBackground);
QColor commentPinHaloColor(bool darkBackground);

// Paints one pin with its tip at `tip`: a dimmed one with
// kStateDimOpacity; `highlighted` (its row selected in the panel) adds a
// ring in the selection's color. Nothing for CommentPinLook::Hidden.
void paintCommentPin(QPainter& painter, const QPointF& tip, int number, CommentPinLook look, bool darkBackground,
                     bool highlighted);

} // namespace mitcad
