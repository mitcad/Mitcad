// SPDX-License-Identifier: MIT
#include "DrawingSheetView.hpp"
#include "framework/ModelMessages.hpp"
#include "view/WindowBoxLook.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <memory>
#include <utility>
#include <vector>

#include <QAction>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QKeySequence>
#include <QLineEdit>
#include <QSet>
#include <QThreadPool>
#include <QEnterEvent>
#include <QHideEvent>
#include <QShowEvent>
#include <QFontMetrics>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QLineF>
#include <QLinearGradient>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPolygonF>
#include <QResizeEvent>
#include <QSvgRenderer>
#include <QTimer>
#include <QToolButton>
#include <QTransform>
#include <QWheelEvent>
#include <QtLogging>

#include "../agent/PrivateMark.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/TextFieldKeys.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/PickList.hpp"
#include "DraftBackground.hpp"
#include "DraftTypedKey.hpp"
#include "DrawingTools.hpp"
#include "StaleView.hpp"
#include "TitleBlockEditor.hpp"
#include "ViewName.hpp"

namespace mitcad::drawings {
namespace {

// The paper's grey under the view (a dark one on a dark theme, mitcad#1008:
// a light grey made the sheet a window in the dark window), the
// selection's blue.
const QColor kBackground(0xd9, 0xdc, 0xe0);
const QColor kDarkBackground(0x2c, 0x2f, 0x34);
// A grid's points on the white paper: the title block editor's and the
// sheet's while Snap to Grid is on (mitcad#4137).
const QColor kGridPoint(0, 0, 0, 70);
// Selection and hover as in the 3D view (mitcad#1041: one role each).
const QColor kSelected = themeColor(ColorRole::Select, false);
const QColor kHovered = themeColor(ColorRole::Hover, false);
// A broken annotation is a warning (mitcad#1040): the warning colour on the
// sheet's paper, with the warning sign.
const QColor kBroken = themeColor(ColorRole::WarningText, false);
// Helvetica's cap height per em (core/model-drawing/src/sheet.rs).
constexpr double kCapHeight = 0.718;
constexpr double kPi = 3.14159265358979323846;
// A right press and release further apart than this (widget px) is a
// drag, not a click: the 3D view's and the sketch's rule (OcctViewer,
// SketchController; mitcad#1085, mitcad#1404).
constexpr double kRightClickPixels = 4.0;
// How opaque the hover's and the picks' marks are (of 255): the line they
// mark shows under them (mitcad#1618).
constexpr int kMarkAlpha = 160;
// The lines of a view whose new scale is worked out (mitcad#1997): lighter
// than the sheet's, so that they read as the old ones, in the hidden edges'
// gray on the white paper.
const QColor kUpdatingInk = themeColor(ColorRole::HiddenEdge, false);

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return {a.at(0).toDouble(), a.at(1).toDouble()};
}

// A box of the `drawing` query on the sheet; null when it gives none.
QRectF boxOf(const QJsonValue& value) {
  const QJsonArray box = value.toArray();
  return box.size() == 2 ? QRectF(pointOf(box.at(0)), pointOf(box.at(1))).normalized() : QRectF();
}

QString arrowPlace(const QPointF& point) {
  return QStringLiteral("%1,%2").arg(point.x(), 0, 'f', 6).arg(point.y(), 0, 'f', 6);
}

// A point of the sheet (mm) as the balloon logs write it (mitcad#4659).
QString sheetPlace(const QPointF& point) {
  return QStringLiteral("%1,%2").arg(point.x(), 0, 'f', 2).arg(point.y(), 0, 'f', 2);
}

// How close two places of a balloon's preview are to be the same (sheet
// mm, mitcad#4659).
constexpr double kSamePlace = 0.01;

bool samePlace(const QPointF& a, const QPointF& b) {
  return std::abs(a.x() - b.x()) <= kSamePlace && std::abs(a.y() - b.y()) <= kSamePlace;
}

// The group of the sheet's groups with this id; empty when there is none.
QJsonObject groupNamed(const QJsonArray& groups, const QString& id) {
  for (const QJsonValue& value : groups) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("id")).toString() == id) {
      return group;
    }
  }
  return {};
}

// A balloon's group as the model draws it (mitcad#4659): its number (its
// first text), where that text goes and where its leader (its first line,
// drawn from its circle to its anchor) ends. False without either.
bool balloonParts(const QJsonObject& group, QString* number, QPointF* at, QPointF* tip) {
  bool text = false;
  bool line = false;
  for (const QJsonValue& value : group.value(QStringLiteral("items")).toArray()) {
    const QJsonObject item = value.toObject();
    if (!text && item.contains(QStringLiteral("text"))) {
      *number = item.value(QStringLiteral("text")).toString();
      *at = pointOf(item.value(QStringLiteral("at")));
      text = true;
    } else if (!line && item.contains(QStringLiteral("line"))) {
      const QJsonArray ends = item.value(QStringLiteral("line")).toArray();
      if (ends.size() == 2) {
        *tip = pointOf(ends.at(1));
        line = true;
      }
    }
  }
  return text && line;
}

// A pill of words over the sheet (the tool's hint, the job's note, the
// hover words): white on a dark, translucent backing, as over the 3D view.
void drawPill(QPainter& painter, const QRectF& pill, const QString& text) {
  painter.setPen(Qt::NoPen);
  painter.setBrush(QColor(0, 0, 0, 160));
  painter.drawRoundedRect(pill, pill.height() / 2.0, pill.height() / 2.0);
  painter.setPen(Qt::white);
  painter.drawText(pill, Qt::AlignCenter, text);
}

QPolygonF polygonOf(const QJsonValue& value) {
  QPolygonF out;
  for (const QJsonValue& p : value.toArray()) {
    out.append(pointOf(p));
  }
  return out;
}

// A shaded face's paint (mitcad#2660): the model's linear gradient in its
// body's colour, `colors[0]` at `from` and `colors[1]` at `to` (sRGB, 0 to
// 1), one colour when they are the same; lighter while its view is worked
// out anew (`dim`).
QBrush shadeBrush(const QJsonObject& item, bool dim) {
  const QJsonArray colors = item.value(QStringLiteral("colors")).toArray();
  const auto colorAt = [&colors, dim](int i) {
    const QJsonArray c = colors.at(i).toArray();
    const auto channel = [&c, dim](int k) {
      double v = std::clamp(c.at(k).toDouble(0.8), 0.0, 1.0);
      if (dim) {
        v = 1.0 - (1.0 - v) / 3.0;
      }
      return static_cast<float>(v);
    };
    return QColor::fromRgbF(channel(0), channel(1), channel(2));
  };
  const QColor first = colorAt(0);
  const QColor second = colorAt(1);
  const QPointF from = pointOf(item.value(QStringLiteral("from")));
  const QPointF to = pointOf(item.value(QStringLiteral("to")));
  if (first == second || QLineF(from, to).length() < 1e-9) {
    return QBrush(first);
  }
  QLinearGradient gradient(from, to);
  gradient.setColorAt(0.0, first);
  gradient.setColorAt(1.0, second);
  gradient.setSpread(QGradient::PadSpread);
  return QBrush(gradient);
}

// A `shade` item's colour `i` (mitcad#4558) as shadeBrush reads it.
QColor shadeColor(const QJsonArray& colors, int i) {
  const QJsonArray c = colors.at(i).toArray();
  const auto channel = [&c](int k) { return static_cast<float>(std::clamp(c.at(k).toDouble(0.8), 0.0, 1.0)); };
  return QColor::fromRgbF(channel(0), channel(1), channel(2));
}

// A shaded area's paint from its colours as read (mitcad#4558), as
// shadeBrush gives it from its item.
QBrush areaBrush(const QColor& first, const QColor& second, const QPointF& from, const QPointF& to) {
  if (first == second || QLineF(from, to).length() < 1e-9) {
    return QBrush(first);
  }
  QLinearGradient gradient(from, to);
  gradient.setColorAt(0.0, first);
  gradient.setColorAt(1.0, second);
  gradient.setSpread(QGradient::PadSpread);
  return QBrush(gradient);
}

// Shaded areas painted with the painter in sheet mm at `zoom` (mitcad#4558),
// as paintItems paints `shade` items: each outlined in its own paint a hair
// wide, so that no seam of the paper shows between neighbouring faces.
void paintAreas(QPainter& painter, const ShadeAreas& areas, double zoom) {
  const double hair = std::max(0.06, 0.75 / std::max(zoom, 1e-6));
  int start = 0;
  for (int k = 0; k < areas.size(); ++k) {
    const int end = areas.ends[static_cast<std::size_t>(k)];
    const auto at = static_cast<std::size_t>(k);
    const QBrush paint = areaBrush(areas.first[at], areas.second[at], areas.from[at], areas.to[at]);
    QPen seam(paint, hair);
    seam.setJoinStyle(Qt::RoundJoin);
    painter.setPen(seam);
    painter.setBrush(paint);
    painter.drawPolygon(areas.points.data() + start, end - start);
    start = end;
  }
}

// How many areas make a layer (DrawingSheetView::setLayeredShades); below
// zero while not set.
int g_layeredShades = -1;

// A group's ink on the sheet: an annotation's own color as the model gives
// it (`color`, #rrggbb; mitcad#3188), else the paper's ink (black on the
// white paper; white on a dark paper chosen in Preferences, mitcad#5227).
QColor groupInk(const QJsonObject& group, const QColor& paperInk) {
  const QColor own(group.value(QStringLiteral("color")).toString());
  return own.isValid() ? own : paperInk;
}

// A group's texts' ink (mitcad#5680): their own color as the model gives it
// (`text_color`, #rrggbb), else the group's. The model gives Auto as black,
// which no annotation color is: the paper's ink, as the lines' Auto.
QColor groupTextInk(const QJsonObject& group, const QColor& paperInk) {
  const QColor own(group.value(QStringLiteral("text_color")).toString());
  if (!own.isValid()) {
    return groupInk(group, paperInk);
  }
  return own == QColor(Qt::black) ? paperInk : own;
}

// A group's opacity, 0 to 255 (`alpha`, mitcad#6137): below 255 for a
// sheet's own line, arc or text drawn faded, as a drafting tile's pen gives
// its own.
int groupAlpha(const QJsonObject& group) {
  return std::clamp(group.value(QStringLiteral("alpha")).toInt(255), 0, 255);
}

// A pen by its name from the table of widths (mm) and dashes (mm) the
// model's `drawing` query gives with the groups (`pens`, mitcad#1112: the
// writers' own table, ISO 128's 0.35 series); a narrow continuous line
// for a pen it does not list. Its dashes and gaps `dashScale` times as
// long (a title block line's Pattern Scale, mitcad#6007).
QPen penOf(const QJsonObject& pens, const QString& name, double dashScale = 1.0) {
  const QJsonObject entry = pens.value(name).toObject();
  const double width = entry.value(QStringLiteral("width")).toDouble(0.18);
  const double scale = dashScale > 0.0 && std::isfinite(dashScale) ? dashScale : 1.0;
  QVector<qreal> dashes;
  for (const QJsonValue& d : entry.value(QStringLiteral("dashes")).toArray()) {
    dashes.append(d.toDouble() * scale);
  }
  QPen pen(Qt::black, width, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
  if (!dashes.isEmpty() && width > 0.0) {
    // In pen widths.
    for (qreal& d : dashes) {
      d /= width;
    }
    pen.setDashPattern(dashes);
  }
  return pen;
}

double distance(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()); }

double dotOf(const QPointF& a, const QPointF& b) { return a.x() * b.x() + a.y() * b.y(); }

// The unit vector along `v`, the sheet's x without a length.
QPointF unitOf(const QPointF& v) {
  const double length = std::hypot(v.x(), v.y());
  return length > 1e-12 ? v / length : QPointF(1.0, 0.0);
}

// How near a section line's handle a press takes it, pixels (mitcad#3954).
constexpr double kHandlePixels = 6.0;

// A dimension's snap (mitcad#1173): its hint ("12 mm × 2") on a light box
// beside where it goes (`at`, widget px).
void paintSnapHint(QPainter& painter, const QPointF& at, const QString& hint) {
  if (hint.isEmpty()) {
    return;
  }
  painter.save();
  const QFontMetricsF metrics(painter.font());
  const QRectF box(at.x() + 10.0, at.y() - 10.0 - metrics.height(), metrics.horizontalAdvance(hint) + 8.0,
                   metrics.height() + 4.0);
  // The light chrome surface, a little see-through, under the selection's
  // blue (a UI color, not the paper's ink).
  QColor fill = themeColor(ColorRole::Surface, false);
  fill.setAlpha(220);
  painter.setPen(Qt::NoPen);
  painter.setBrush(fill);
  painter.drawRoundedRect(box, 3.0, 3.0);
  painter.setPen(kSelected);
  painter.drawText(box, Qt::AlignCenter, hint);
  painter.restore();
}

// A key pressed without Ctrl, Alt, Shift or Meta (the keypad's flag aside).
bool unmodified(const QKeyEvent* key) {
  return !(key->modifiers() & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier));
}

// How far a point is from a segment.
double segmentDistance(const QPointF& p, const QLineF& line) {
  const QPointF d = line.p2() - line.p1();
  const double length = d.x() * d.x() + d.y() * d.y();
  double t = 0.0;
  if (length > 1e-24) {
    const QPointF w = p - line.p1();
    t = std::clamp((w.x() * d.x() + w.y() * d.y()) / length, 0.0, 1.0);
  }
  return distance(p, line.p1() + d * t);
}

// The middle of a datum's triangle or a frame's arrow: its corners'
// average (mitcad#1295).
QPointF tipCenter(const QPolygonF& tip) {
  QPointF sum;
  for (const QPointF& p : tip) {
    sum += p;
  }
  return tip.isEmpty() ? sum : sum / static_cast<double>(tip.size());
}

// Whether a sheet point is on a datum's triangle or a frame's arrow, or
// within `reach` (sheet mm) of its outline.
bool onTip(const QPolygonF& tip, const QPointF& at, double reach) {
  if (tip.size() < 3) {
    return false;
  }
  if (tip.containsPoint(at, Qt::OddEvenFill)) {
    return true;
  }
  for (qsizetype i = 0; i < tip.size(); ++i) {
    if (segmentDistance(at, QLineF(tip[i], tip[(i + 1) % tip.size()])) <= reach) {
      return true;
    }
  }
  return false;
}

// Whether a drag of the annotation's tip moves its arrow alone: a note's
// text and a balloon's circle stay where they are (mitcad#3186), while a
// datum's square and a frame follow their tips.
bool keepsLabelOnTipDrag(const QString& type) {
  return type == QStringLiteral("note") || type == QStringLiteral("balloon");
}

// Whether the annotation is a dimension (mitcad#3466: dragged alone, it
// shows its preview where it goes without its whole box).
bool isDimensionType(const QString& type) {
  return type == QStringLiteral("linear") || type == QStringLiteral("ordinate") || type == QStringLiteral("angle") ||
         type == QStringLiteral("radius") || type == QStringLiteral("diameter");
}

// A text item's width on the sheet (mm) as it is painted (mitcad#4412):
// the model's `width`, else as wide as the font writes it at that height.
double textWidth(const QJsonObject& item) {
  const QJsonValue width = item.value(QStringLiteral("width"));
  if (width.isDouble()) {
    return width.toDouble();
  }
  const double height = item.value(QStringLiteral("height")).toDouble();
  return sheetTextFace(item.value(QStringLiteral("text")).toString(), 100.0, 0.0).advance / 100.0 * height /
         kCapHeight;
}

// A text item's area on the sheet: from its baseline up to its height,
// as wide as it is painted (mitcad#4412: the model's width).
QPolygonF textArea(const QJsonObject& item) {
  const double height = item.value(QStringLiteral("height")).toDouble();
  const double angle = item.value(QStringLiteral("angle")).toDouble();
  const QString anchor = item.value(QStringLiteral("anchor")).toString();
  const double width = textWidth(item);
  double start = 0.0;
  if (anchor == QStringLiteral("middle")) {
    start = -width / 2.0;
  } else if (anchor == QStringLiteral("end")) {
    start = -width;
  }
  const QPointF at = pointOf(item.value(QStringLiteral("at")));
  const QPointF along(std::cos(angle), std::sin(angle));
  const QPointF up(-std::sin(angle), std::cos(angle));
  return QPolygonF({at + along * start, at + along * (start + width), at + along * (start + width) + up * height,
                    at + along * start + up * height});
}

// How far an annotation's outline is drawn around its box, mm of paper.
constexpr double kOutlineRoom = 1.0;

// The rectangle around text areas (textArea's), turned as the first of them
// is, `room` (mm) wider on every side; empty without any.
QPolygonF textBlock(const QVector<QPolygonF>& texts, double room) {
  if (texts.isEmpty()) {
    return {};
  }
  const QPointF origin = texts.first().at(0);
  const QPointF side = texts.first().at(3) - origin;
  const double height = std::hypot(side.x(), side.y());
  if (height <= 0.0) {
    return {};
  }
  const QPointF up = side / height;
  const QPointF along(up.y(), -up.x());
  double left = std::numeric_limits<double>::infinity();
  double bottom = left;
  double right = -left;
  double top = -left;
  for (const QPolygonF& text : texts) {
    for (const QPointF& corner : text) {
      const QPointF d = corner - origin;
      const double x = QPointF::dotProduct(d, along);
      const double y = QPointF::dotProduct(d, up);
      left = std::min(left, x);
      right = std::max(right, x);
      bottom = std::min(bottom, y);
      top = std::max(top, y);
    }
  }
  left -= room;
  right += room;
  bottom -= room;
  top += room;
  return QPolygonF({origin + along * left + up * bottom, origin + along * right + up * bottom,
                    origin + along * right + up * top, origin + along * left + up * top});
}

// Whether a table takes a text typed in its cells on the sheet: a custom
// table (mitcad#5430), an inspection table (mitcad#6963).
bool hasTypedCells(const QString& type) {
  return type == QStringLiteral("custom_table") || type == QStringLiteral("inspection_table");
}

// Whether it is a page of the Notebook in its frame (mitcad#8137).
bool isNotebookPage(const SheetAnnotation& a) {
  return a.type == QStringLiteral("notebook_page");
}

// The blocks a click that selects takes an annotation in, besides what it
// draws (mitcad#7454): a text's and a note's lines of text together (a
// text's as wide as the outline drawn around it, a note's never its
// leader), and a table's cells. A split table's (mitcad#5522) are its
// blocks each, not what lies between them; the box of a hole table, which
// also holds its tags on the view, is none.
QVector<QPolygonF> annotationBlocks(const SheetAnnotation& a, const QVector<QPolygonF>& texts) {
  if (a.box.isNull()) {
    return {};
  }
  if (hasTypedCells(a.type) || isNotebookPage(a)) {
    return {QPolygonF(a.box)};
  }
  QVector<QPolygonF> out;
  if (const QRectF own = boxOf(a.json.value(QStringLiteral("text_box"))); !own.isEmpty()) {
    // A note's box, its own width whatever its lines' (mitcad#8119).
    out.append(QPolygonF(own));
  } else if (a.type == QStringLiteral("text") || a.type == QStringLiteral("note")) {
    const QPolygonF block = textBlock(texts, a.type == QStringLiteral("text") ? kOutlineRoom : 0.0);
    if (!block.isEmpty()) {
      out.append(block);
    }
  } else if (a.type == QStringLiteral("parts_list") || a.type == QStringLiteral("hole_table") ||
             a.type == QStringLiteral("bend_table") || a.type == QStringLiteral("parameter_table")) {
    const QJsonObject grid = a.json.value(QStringLiteral("grid")).toObject();
    QJsonArray blocks = grid.value(QStringLiteral("blocks")).toArray();
    if (blocks.isEmpty()) {
      blocks.append(grid);
    }
    for (const QJsonValue& value : std::as_const(blocks)) {
      const QJsonObject block = value.toObject();
      const QJsonArray x = block.value(QStringLiteral("x")).toArray();
      if (x.size() < 2) {
        continue;
      }
      out.append(QPolygonF(QRectF(QPointF(x.first().toDouble(), block.value(QStringLiteral("bottom")).toDouble()),
                                  QPointF(x.last().toDouble(), block.value(QStringLiteral("top")).toDouble()))
                               .normalized()));
    }
  }
  return out;
}

// How far a sheet point is from what an annotation draws, mm; less than 0
// when it is not within `reach` of it.
double annotationGap(const SheetAnnotation& a, const QPointF& sheet, double reach) {
  if (a.lines.isEmpty() && a.areas.isEmpty()) {
    // Nothing drawn (a broken one): its box.
    return !a.box.isNull() &&
                   a.box.adjusted(-kOutlineRoom, -kOutlineRoom, kOutlineRoom, kOutlineRoom).contains(sheet)
               ? 0.0
               : -1.0;
  }
  double d = std::numeric_limits<double>::infinity();
  for (const QLineF& line : a.lines) {
    d = std::min(d, segmentDistance(sheet, line));
  }
  for (const QPolygonF& shape : a.areas) {
    if (shape.containsPoint(sheet, Qt::OddEvenFill)) {
      return 0.0;
    }
    for (qsizetype i = 0; i < shape.size(); ++i) {
      d = std::min(d, segmentDistance(sheet, QLineF(shape[i], shape[(i + 1) % shape.size()])));
    }
  }
  return d <= reach ? d : -1.0;
}

} // namespace

ShadeAreas readShadeAreas(const QJsonArray& items, int count) {
  ShadeAreas out;
  const int n = std::min(count, static_cast<int>(items.size()));
  const auto reserved = static_cast<std::size_t>(std::max(n, 0));
  out.points.reserve(reserved * 3);
  out.ends.reserve(reserved);
  out.from.reserve(reserved);
  out.to.reserve(reserved);
  out.first.reserve(reserved);
  out.second.reserve(reserved);
  const QString shade = QStringLiteral("shade");
  const QString from = QStringLiteral("from");
  const QString to = QStringLiteral("to");
  const QString colors = QStringLiteral("colors");
  for (int i = 0; i < n; ++i) {
    const QJsonObject item = items.at(i).toObject();
    const QJsonArray corners = item.value(shade).toArray();
    if (corners.isEmpty()) {
      continue;
    }
    for (const QJsonValue& corner : corners) {
      out.points.push_back(pointOf(corner));
    }
    out.ends.push_back(static_cast<int>(out.points.size()));
    out.from.push_back(pointOf(item.value(from)));
    out.to.push_back(pointOf(item.value(to)));
    const QJsonArray paint = item.value(colors).toArray();
    out.first.push_back(shadeColor(paint, 0));
    out.second.push_back(shadeColor(paint, 1));
  }
  return out;
}

QImage paintShadeLayer(const ShadeAreas& areas, const ShadeFrame& frame) {
  QImage image(frame.pixels.expandedTo(QSize(1, 1)), QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(frame.ratio);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  // As the sheet picture's painter has the sheet (paintSheet, paintItems).
  painter.translate(-frame.at);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.translate(frame.origin);
  painter.scale(frame.zoom, -frame.zoom);
  paintAreas(painter, areas, frame.zoom);
  painter.end();
  return image;
}

SheetTextFace sheetTextFace(const QString& text, double pixels, double width, const QPaintDevice* device, bool bold,
                            bool italic) {
  SheetTextFace face;
  const int size = std::max(1, static_cast<int>(std::lround(pixels)));
  face.font = QFont(QStringLiteral("Helvetica"));
  face.font.setStyleHint(QFont::SansSerif);
  // A table's styled header (mitcad#5247) and a styled text (mitcad#5430):
  // the font's own faces, as the PDF writes them; an underline is a line
  // item of its own.
  face.font.setBold(bold);
  face.font.setItalic(italic);
  // Advances as the font's outlines have them, not snapped to pixels, and
  // no pairs moved closer: as the PDF writes Helvetica.
  face.font.setHintingPreference(QFont::PreferNoHinting);
  face.font.setKerning(false);
  face.font.setPixelSize(size);
  face.stretchY = pixels / size;
  const double natural = (device != nullptr ? QFontMetricsF(face.font, device) : QFontMetricsF(face.font))
                             .horizontalAdvance(text);
  if (width > 0.0 && natural > 0.0) {
    face.stretchX = width / natural;
    face.advance = width;
  } else {
    face.stretchX = face.stretchY;
    face.advance = natural * face.stretchY;
  }
  return face;
}

DrawingSheetView::DrawingSheetView(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("drawingSheet"));
  setMouseTracking(true);
  setFocusPolicy(Qt::StrongFocus);
  setAutoFillBackground(false);
}

void DrawingSheetView::setTitleBlockEditor(TitleBlockEditor* editor) {
  if (editor == m_blockEditor) {
    return;
  }
  m_blockEditor = editor;
  m_drag = Drag::None;
  setDraggedCallout({});
  // The model's title block hidden under the editor's, or shown again.
  sheetMoved();
}

void DrawingSheetView::setSheet(const QJsonObject& sheet) {
  // The views' new lines are here (mitcad#1997).
  clearUpdating();
  // An edit timed to the screen (mitcad#4659): its sheet came.
  if (m_editClock.isValid()) {
    m_editSheetCame = true;
  }
  setDraggedCallout({});
  const double w = sheet.value(QStringLiteral("width")).toDouble(297.0);
  const double h = sheet.value(QStringLiteral("height")).toDouble(210.0);
  const bool resized = w != m_width || h != m_height;
  m_width = w;
  m_height = h;
  const SheetView* before = view(m_selected);
  const bool calloutSelected = before != nullptr && before->callout;
  m_views.clear();
  // The sheet's own views, then those of other sheets it draws the line,
  // the circle or the arrow of (mitcad#6961).
  QJsonArray listed = sheet.value(QStringLiteral("views")).toArray();
  const qsizetype own = listed.size();
  for (const QJsonValue& callout : sheet.value(QStringLiteral("callouts")).toArray()) {
    listed.append(callout);
  }
  for (qsizetype place = 0; place < listed.size(); ++place) {
    const QJsonObject v = listed.at(place).toObject();
    SheetView entry;
    entry.callout = place >= own;
    entry.id = v.value(QStringLiteral("id")).toInt();
    entry.type = v.value(QStringLiteral("type")).toString();
    entry.parent = v.value(QStringLiteral("parent")).toInt();
    entry.label = v.value(QStringLiteral("label")).toString();
    entry.error = mitcad::modelMessage(mitcad::userText(v.value(QStringLiteral("error")).toString()));
    const QJsonArray box = v.value(QStringLiteral("box")).toArray();
    if (box.size() == 2) {
      entry.box = QRectF(pointOf(box.at(0)), pointOf(box.at(1))).normalized();
    }
    // Its label's box, which a drag moves (mitcad#1909).
    const QJsonArray labelBox = v.value(QStringLiteral("label_box")).toArray();
    if (labelBox.size() == 2) {
      entry.labelBox = QRectF(pointOf(labelBox.at(0)), pointOf(labelBox.at(1))).normalized();
    }
    // A section's letters on its parent's cutting line, each of which a
    // drag moves (mitcad#3466).
    const QJsonArray letterBoxes = v.value(QStringLiteral("letter_boxes")).toArray();
    for (int end = 0; end < 2 && end < static_cast<int>(letterBoxes.size()); ++end) {
      const QJsonArray corners = letterBoxes.at(end).toArray();
      if (corners.size() == 2) {
        entry.letterBoxes[end] = QRectF(pointOf(corners.at(0)), pointOf(corners.at(1))).normalized();
      }
    }
    // Its line on its parent, whose corners and arrows a drag moves once
    // it is selected (mitcad#3954).
    const QJsonObject cut = v.value(QStringLiteral("cut_line")).toObject();
    if (!cut.isEmpty()) {
      entry.cutKind = cut.value(QStringLiteral("kind")).toString();
      for (const QJsonValue& corner : cut.value(QStringLiteral("corners")).toArray()) {
        entry.cutCorners.append(pointOf(corner));
      }
      const QJsonArray ends = cut.value(QStringLiteral("ends")).toArray();
      const QJsonArray outward = cut.value(QStringLiteral("outward")).toArray();
      for (int end = 0; end < 2 && end < static_cast<int>(ends.size()) && end < static_cast<int>(outward.size());
           ++end) {
        entry.arrowEnds[end] = pointOf(ends.at(end));
        entry.arrowOutward[end] = pointOf(outward.at(end));
        entry.arrowCount = end + 1;
      }
      // Where its depth ends behind each leg (mitcad#6983).
      for (const QJsonValue& depthValue : cut.value(QStringLiteral("depth_lines")).toArray()) {
        const QJsonObject depth = depthValue.toObject();
        const QJsonArray line = depth.value(QStringLiteral("line")).toArray();
        if (line.size() == 2) {
          SheetView::DepthLine ends;
          ends.leg = depth.value(QStringLiteral("leg")).toInt();
          ends.line = QLineF(pointOf(line.at(0)), pointOf(line.at(1)));
          ends.behind = pointOf(depth.value(QStringLiteral("behind")));
          entry.depthLines.append(ends);
        }
      }
    }
    entry.json = v;
    m_views.append(entry);
  }
  m_annotations.clear();
  for (const QJsonValue& value : sheet.value(QStringLiteral("annotations")).toArray()) {
    const QJsonObject a = value.toObject();
    SheetAnnotation entry;
    entry.id = a.value(QStringLiteral("id")).toInt();
    entry.view = a.value(QStringLiteral("view")).toInt();
    entry.type = a.value(QStringLiteral("type")).toString();
    entry.label = a.value(QStringLiteral("label")).toString();
    entry.broken = a.value(QStringLiteral("broken")).toBool();
    entry.error = mitcad::modelMessage(mitcad::userText(a.value(QStringLiteral("error")).toString()));
    const QJsonArray box = a.value(QStringLiteral("box")).toArray();
    if (box.size() == 2) {
      entry.box = QRectF(pointOf(box.at(0)), pointOf(box.at(1))).normalized();
    }
    entry.json = a;
    m_annotations.append(entry);
  }
  // The model's annotations its views bring in (Model Annotations), which
  // no click selects: numbered from -1 down, apart from the drawing's own.
  m_modelItems.clear();
  QHash<QString, qsizetype> modelItemGroups;
  for (const QJsonValue& value : sheet.value(QStringLiteral("model_items")).toArray()) {
    const QJsonObject a = value.toObject();
    SheetAnnotation entry;
    entry.id = -1 - static_cast<int>(m_modelItems.size());
    entry.view = a.value(QStringLiteral("view")).toInt();
    entry.type = a.value(QStringLiteral("type")).toString();
    entry.label = a.value(QStringLiteral("label")).toString();
    entry.box = boxOf(a.value(QStringLiteral("box")));
    entry.json = a;
    modelItemGroups.insert(QStringLiteral("M:") + a.value(QStringLiteral("name")).toString(), m_modelItems.size());
    m_modelItems.append(entry);
  }
  // Shaded views' areas in layers of their own, kept by their keys
  // (mitcad#4558): the groups keep their lines.
  int layeredAreas = 0;
  m_groups = takeShadeLayers(sheet.value(QStringLiteral("groups")).toArray(), &layeredAreas);
  m_pens = sheet.value(QStringLiteral("pens")).toObject();
  m_annotationColors = sheet.value(QStringLiteral("annotation_colors")).toArray();
  // For UI tests: the annotations drawn in a color of their own
  // (mitcad#3188), when they change.
  {
    QStringList colored;
    for (const QJsonValue& groupValue : std::as_const(m_groups)) {
      const QJsonObject group = groupValue.toObject();
      const QString groupId = group.value(QStringLiteral("id")).toString();
      const QString color = group.value(QStringLiteral("color")).toString();
      // Its texts' own ink (mitcad#5680), after it: `text #rrggbb`.
      const QString textColor = group.value(QStringLiteral("text_color")).toString();
      if (!groupId.startsWith(QLatin1Char('A')) || (color.isEmpty() && textColor.isEmpty())) {
        continue;
      }
      QString shown = QStringLiteral("%1 %2").arg(groupId.mid(1), color.isEmpty() ? QStringLiteral("auto") : color);
      if (!textColor.isEmpty()) {
        shown += QStringLiteral(" text %1").arg(textColor);
      }
      colored << shown;
    }
    const QString logged = QStringLiteral("Drawing annotation colors: %1")
                               .arg(colored.isEmpty() ? QStringLiteral("none") : colored.join(QStringLiteral(", ")));
    if (logged != m_loggedColors) {
      m_loggedColors = logged;
      qDebug().noquote() << logged;
    }
  }
  // For UI tests: the views' thin phantom lines (an explode view's trail
  // lines, mitcad#2113), when their count changes.
  {
    int phantom = 0;
    for (const QJsonValue& groupValue : std::as_const(m_groups)) {
      const QJsonObject group = groupValue.toObject();
      if (!group.value(QStringLiteral("id")).toString().startsWith(QStringLiteral("view-"))) {
        continue;
      }
      for (const QJsonValue& item : group.value(QStringLiteral("items")).toArray()) {
        phantom += item.toObject().value(QStringLiteral("pen")).toString() == QLatin1String("phantom") ? 1 : 0;
      }
    }
    const QString logged = QStringLiteral("Drawing phantom lines: %1").arg(phantom);
    if (logged != m_loggedPhantom) {
      m_loggedPhantom = logged;
      qDebug().noquote() << logged;
    }
  }
  // Each annotation's lines and texts, from its group (`A<id>`; one of the
  // model's `M:<name>`).
  QVector<int> hasText;
  QHash<int, QVector<QPolygonF>> texts; // each one's text areas by its id
  for (const QJsonValue& groupValue : std::as_const(m_groups)) {
    const QJsonObject group = groupValue.toObject();
    const QString groupId = group.value(QStringLiteral("id")).toString();
    bool numbered = false;
    const int owner = groupId.startsWith(QLatin1Char('A')) ? groupId.mid(1).toInt(&numbered) : 0;
    SheetAnnotation* entry = nullptr;
    for (SheetAnnotation& a : m_annotations) {
      if (numbered && a.id == owner) {
        entry = &a;
      }
    }
    if (const auto item = modelItemGroups.constFind(groupId); item != modelItemGroups.constEnd()) {
      entry = &m_modelItems[item.value()];
    }
    if (entry == nullptr) {
      continue;
    }
    for (const QJsonValue& itemValue : group.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = itemValue.toObject();
      if (item.contains(QStringLiteral("line"))) {
        const QJsonArray line = item.value(QStringLiteral("line")).toArray();
        entry->lines.append(QLineF(pointOf(line.at(0)), pointOf(line.at(1))));
      } else if (item.contains(QStringLiteral("arc"))) {
        const QJsonObject arc = item.value(QStringLiteral("arc")).toObject();
        const QPointF c = pointOf(arc.value(QStringLiteral("center")));
        const double r = arc.value(QStringLiteral("radius")).toDouble();
        const double start = arc.value(QStringLiteral("start")).toDouble();
        const double end = arc.value(QStringLiteral("end")).toDouble();
        if (entry->arcRadius <= 0.0) {
          entry->arcCenter = c;
          entry->arcRadius = r;
          entry->arcTurn = end - start;
        }
        constexpr int kSteps = 24;
        QPointF last(c.x() + r * std::cos(start), c.y() + r * std::sin(start));
        for (int i = 1; i <= kSteps; ++i) {
          const double a = start + (end - start) * i / kSteps;
          const QPointF next(c.x() + r * std::cos(a), c.y() + r * std::sin(a));
          entry->lines.append(QLineF(last, next));
          last = next;
        }
      } else if (item.contains(QStringLiteral("polyline"))) {
        const QPolygonF points = polygonOf(item.value(QStringLiteral("polyline")));
        for (qsizetype i = 1; i < points.size(); ++i) {
          entry->lines.append(QLineF(points[i - 1], points[i]));
        }
        if (item.value(QStringLiteral("closed")).toBool() && points.size() > 2) {
          entry->lines.append(QLineF(points.last(), points.first()));
        }
      } else if (item.contains(QStringLiteral("fill"))) {
        const QPolygonF fill = polygonOf(item.value(QStringLiteral("fill")));
        entry->areas.append(fill);
        // A datum's triangle, a frame's arrow: its tip (mitcad#1295); a
        // note's or a balloon's arrowhead (mitcad#3186); a surface finish
        // symbol's leader arrow and a weld symbol's arrow on a view
        // (mitcad#4170).
        const bool tipped = entry->type == QStringLiteral("datum") || entry->type == QStringLiteral("frame") ||
                            keepsLabelOnTipDrag(entry->type) ||
                            (entry->view != 0 && (entry->type == QStringLiteral("finish") ||
                                                  entry->type == QStringLiteral("weld")));
        if (tipped && entry->tip.isEmpty()) {
          entry->tip = fill;
        }
        if (entry->type == QStringLiteral("hole_callout") && entry->arrow.isEmpty()) {
          entry->arrow = fill;
        }
      } else if (item.contains(QStringLiteral("text"))) {
        const QPolygonF text = textArea(item);
        if (!hasText.contains(entry->id)) {
          hasText.append(entry->id);
          entry->handle = text.boundingRect().center();
        }
        entry->areas.append(text);
        texts[entry->id].append(text);
      }
    }
  }
  for (SheetAnnotation& a : m_annotations) {
    a.blocks = annotationBlocks(a, texts.value(a.id));
    if (!hasText.contains(a.id)) {
      a.handle = a.lines.isEmpty() ? a.box.center() : a.lines.first().center();
    }
    // A surface finish symbol on a view without a leader (mitcad#4170): its
    // root, where its first line (a leg) starts, is its tip.
    if (a.view != 0 && a.type == QStringLiteral("finish") && a.tip.isEmpty() && !a.lines.isEmpty()) {
      const QPointF root = a.lines.first().p1();
      constexpr double kRoot = 0.6;
      a.tip = QPolygonF({root + QPointF(-kRoot, -kRoot), root + QPointF(kRoot, -kRoot), root + QPointF(kRoot, kRoot),
                         root + QPointF(-kRoot, kRoot)});
    }
  }
  for (SheetAnnotation& a : m_modelItems) {
    if (!hasText.contains(a.id)) {
      a.handle = a.lines.isEmpty() ? a.box.center() : a.lines.first().center();
    }
  }
  // What a moved picture of the sheet must cover (mitcad#3390): the paper,
  // the views and their labels, the annotations' boxes, lines and texts.
  m_contentBox = QRectF(0.0, 0.0, w, h);
  const auto addBox = [this](const QRectF& box) {
    if (box.width() > 0.0 || box.height() > 0.0) {
      m_contentBox = m_contentBox.united(box);
    }
  };
  for (const SheetView& v : std::as_const(m_views)) {
    addBox(v.box);
    addBox(v.labelBox);
    addBox(v.letterBoxes[0]);
    addBox(v.letterBoxes[1]);
  }
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    addBox(a.box);
    for (const QLineF& line : a.lines) {
      addBox(QRectF(line.p1(), line.p2()).normalized());
    }
    for (const QPolygonF& area : a.areas) {
      addBox(area.boundingRect());
    }
  }
  // A selected view that left the sheet is not selected by what is left of
  // it here (mitcad#6961).
  if (const SheetView* now = view(m_selected); now == nullptr || (now->callout && !calloutSelected)) {
    m_selected = 0;
  }
  if (annotation(m_selectedAnnotation) == nullptr) {
    m_selectedAnnotation = 0;
  }
  m_moreViews.removeIf([this](int id) { return view(id) == nullptr || view(id)->callout; });
  m_moreAnnotations.removeIf([this](int id) { return annotation(id) == nullptr; });
  if (m_selected == 0 && m_selectedAnnotation == 0) {
    if (!m_moreViews.isEmpty()) {
      m_selected = m_moreViews.takeFirst();
    } else if (!m_moreAnnotations.isEmpty()) {
      m_selectedAnnotation = m_moreAnnotations.takeFirst();
    }
  }
  if (view(m_parentView) == nullptr) {
    m_parentView = 0;
  }
  // The zoom and the pan kept for the model's next answer (mitcad#751):
  // fitted the first time and for another size only.
  if (resized || !m_everFitted) {
    fit();
  }
  // The out-of-date views' markers (mitcad#3649), placed by sheetMoved.
  updateStaleMarkers();
  sheetMoved();
  // The layered areas counted as the items they came as (mitcad#4558).
  int items = layeredAreas;
  int marks = 0;
  m_shadedAreas = layeredAreas;
  // A cut sheet's cutting paths drawn over it (mitcad#2570): the loops the
  // torch cuts, one polyline each.
  int cutPaths = -1;
  bool frame = false;
  bool titleBlock = false;
  bool zones = false;
  for (const QJsonValue& group : std::as_const(m_groups)) {
    const QJsonObject g = group.toObject();
    const QJsonArray groupItems = g.value(QStringLiteral("items")).toArray();
    items += static_cast<int>(groupItems.size());
    for (const QJsonValue& item : groupItems) {
      m_shadedAreas += item.toObject().contains(QStringLiteral("shade")) ? 1 : 0;
    }
    const QString kind = g.value(QStringLiteral("class")).toString();
    if (kind == QStringLiteral("center-mark")) {
      ++marks;
    }
    if (kind == QStringLiteral("cut-path")) {
      cutPaths = std::max(cutPaths, 0);
      for (const QJsonValue& item : groupItems) {
        cutPaths += item.toObject().contains(QStringLiteral("polyline")) ? 1 : 0;
      }
    }
    frame = frame || kind == QStringLiteral("frame");
    titleBlock = titleBlock || kind == QStringLiteral("title-block");
    zones = zones || kind == QStringLiteral("zones");
  }
  qDebug().noquote() << QStringLiteral("Drawing sheet drawn: %1 views, %2 items, %3 center marks")
                            .arg(own)
                            .arg(items)
                            .arg(marks);
  if (cutPaths >= 0) {
    qDebug().noquote() << QStringLiteral("Drawing cutting paths drawn: %1 loops").arg(cutPaths);
  }
  // Whether the sheet shows a frame and a title block (mitcad#2325: a
  // template may leave either out), when it changes.
  const QString border = QStringLiteral("Drawing sheet border: frame %1, title block %2")
                             .arg(frame ? QStringLiteral("yes") : QStringLiteral("no"),
                                  titleBlock ? QStringLiteral("yes") : QStringLiteral("no"));
  if (border != m_loggedBorder) {
    m_loggedBorder = border;
    qDebug().noquote() << border;
  }
  // Whether its frame is marked with zones (mitcad#6959), when it changes.
  if (zones != m_loggedZones) {
    m_loggedZones = zones;
    qDebug().noquote() << QStringLiteral("Drawing sheet zones: %1")
                              .arg(zones ? QStringLiteral("yes") : QStringLiteral("no"));
  }
  logAnnotations();
  logPlaces();
  logLabels();
}

void DrawingSheetView::logLabels() {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  for (const SheetView& v : std::as_const(m_views)) {
    if (v.labelBox.isEmpty()) {
      continue;
    }
    const QJsonArray offset = v.json.value(QStringLiteral("label_offset")).toArray();
    lines << (offset.size() == 2 ? QStringLiteral("Drawing view %1 label offset %2,%3")
                                       .arg(v.id)
                                       .arg(offset.at(0).toDouble(), 0, 'f', 1)
                                       .arg(offset.at(1).toDouble(), 0, 'f', 1)
                                 : QStringLiteral("Drawing view %1 label offset none").arg(v.id));
    // The zone its label names (mitcad#6959).
    if (const QString zone = v.json.value(QStringLiteral("zone")).toString(); !zone.isEmpty()) {
      lines << QStringLiteral("Drawing view %1 zone %2").arg(v.id).arg(zone);
    }
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_loggedLabels) {
    return;
  }
  m_loggedLabels = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

int DrawingSheetView::labelAt(const QPointF& sheet) const {
  // A little room round its letters: 1 mm of paper, 3 pixels at least.
  const double room = std::max(1.0, 3.0 / m_zoom);
  for (const SheetView& v : std::as_const(m_views)) {
    if (!v.labelBox.isEmpty() && v.labelBox.adjusted(-room, -room, room, room).contains(sheet)) {
      return v.id;
    }
  }
  return 0;
}

int DrawingSheetView::letterAt(const QPointF& sheet, int* end) const {
  // As a label: a little room round the letter.
  const double room = std::max(1.0, 3.0 / m_zoom);
  for (const SheetView& v : std::as_const(m_views)) {
    for (int i = 0; i < 2; ++i) {
      if (!v.letterBoxes[i].isEmpty() && v.letterBoxes[i].adjusted(-room, -room, room, room).contains(sheet)) {
        if (end != nullptr) {
          *end = i;
        }
        return v.id;
      }
    }
  }
  return 0;
}

void DrawingSheetView::sheetMoved() {
  m_sheetPainted = false;
  m_paintWhy = QStringLiteral("changed");
  placeStaleMarkers();
  update();
}

void DrawingSheetView::sheetMotion() {
  // Painted again only when the picture cannot show it (paintEvent), and
  // after the motion.
  ++m_motionSteps;
  settleLater();
  placeStaleMarkers();
  update();
}

QToolButton* DrawingSheetView::staleMarker(int id) const { return m_staleMarkers.value(id, nullptr); }

void DrawingSheetView::updateStaleMarkers() {
  QHash<int, QToolButton*> kept;
  for (const SheetView& v : std::as_const(m_views)) {
    if (v.callout || !staleMarked(v.json) || (v.box.width() <= 0.0 && v.box.height() <= 0.0)) {
      continue;
    }
    QToolButton* marker = m_staleMarkers.take(v.id);
    if (marker == nullptr) {
      marker = new QToolButton(this);
      marker->setObjectName(QStringLiteral("drawingViewOutOfDate%1").arg(v.id));
      marker->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
      marker->setCursor(Qt::ArrowCursor);
      marker->setFocusPolicy(Qt::TabFocus);
      // The warning's box (ui-conventions, "Messages and severity"): its
      // text and ring on its fill, the warning's triangle beside the words.
      setRoleStyleSheet(marker, ColorRole::WarningText,
                        QStringLiteral("QToolButton { color: %1; background: %2; border: 1px solid %1;"
                                       " border-radius: 3px; padding: 1px 4px; }"),
                        ColorRole::WarningFill);
      const int id = v.id;
      connect(marker, &QToolButton::clicked, this, [this, id] {
        qDebug().noquote() << QStringLiteral("Drawing view %1 out-of-date marker clicked").arg(id);
        emit staleMarkerClicked(id);
      });
    }
    const QString text = staleText(v.json);
    marker->setIcon(noticeIcon(NoticeLevel::Warning));
    marker->setText(text);
    marker->setToolTip(staleTip(v.json));
    // Read out as what it says, "8 bodies not shown" (mitcad#3649).
    marker->setAccessibleName(text);
    marker->setAccessibleDescription(staleTip(v.json));
    marker->adjustSize();
    kept.insert(v.id, marker);
  }
  for (QToolButton* gone : std::as_const(m_staleMarkers)) {
    gone->hide();
    gone->deleteLater();
  }
  m_staleMarkers = kept;
}

QRect DrawingSheetView::staleMarkerPlace(const SheetView& v, const QSize& size, const QVector<QRect>& taken,
                                         bool* clear) const {
  const auto inWidget = [this](const QRectF& sheet) {
    return QRectF(toWidget(sheet.topLeft()), toWidget(sheet.bottomRight())).normalized().toAlignedRect();
  };
  const QRect box = inWidget(v.box);
  constexpr int kGap = 4;
  const int w = size.width();
  const int h = size.height();
  // Above it at its left and at its right, beside it at its top, below it.
  const QPoint corners[] = {
      {box.left(), box.top() - kGap - h},     {box.right() - w, box.top() - kGap - h},
      {box.left() - kGap - w, box.top()},     {box.right() + kGap, box.top()},
      {box.left(), box.bottom() + kGap},
  };
  QVector<QRect> obstacles = taken;
  for (const SheetView& other : std::as_const(m_views)) {
    if (other.id != v.id && (other.box.width() > 0.0 || other.box.height() > 0.0)) {
      obstacles.append(inWidget(other.box));
    }
    if (!other.labelBox.isEmpty()) {
      obstacles.append(inWidget(other.labelBox));
    }
  }
  // The dimensions and notes, the view's own ones beside its box too.
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (!a.box.isNull()) {
      obstacles.append(inWidget(a.box));
    }
  }
  const auto isFree = [&obstacles](const QRect& place) {
    return std::none_of(obstacles.cbegin(), obstacles.cend(), [&place](const QRect& o) { return o.intersects(place); });
  };
  // A clear place in sight first, then a clear one anywhere.
  for (const bool inSight : {true, false}) {
    for (const QPoint& corner : corners) {
      const QRect place(corner, size);
      if (isFree(place) && (!inSight || rect().contains(place))) {
        *clear = true;
        return place;
      }
    }
  }
  *clear = false;
  return {corners[0], size};
}

void DrawingSheetView::placeStaleMarkers() {
  QVector<QRect> taken;
  for (const SheetView& v : std::as_const(m_views)) {
    QToolButton* marker = m_staleMarkers.value(v.id, nullptr);
    if (marker == nullptr) {
      continue;
    }
    bool clear = false;
    const QRect place = staleMarkerPlace(v, marker->sizeHint(), taken, &clear);
    taken.append(place);
    marker->setGeometry(place);
    // Under the title block editor the sheet is the editor's; a tool's
    // clicks go through it to the sheet.
    marker->setVisible(m_blockEditor == nullptr && rect().intersects(place));
    marker->setAttribute(Qt::WA_TransparentForMouseEvents, m_pick != SheetPick::None);
  }
}

bool DrawingSheetView::pictureMoved() const { return m_zoom != m_pictureZoom || m_origin != m_pictureOrigin; }

bool DrawingSheetView::pictureCovers() const {
  const double k = m_zoom / m_pictureZoom;
  const QRectF shown(m_origin + (m_pictureAt - m_pictureOrigin) * k, m_sheetPicture.deviceIndependentSize() * k);
  // The paper's shadow, the lines' widths and the texts beside their
  // boxes: a few pixels more.
  const QRectF content = QRectF(toWidget(m_contentBox.bottomLeft()), toWidget(m_contentBox.topRight()))
                             .normalized()
                             .adjusted(-8.0, -8.0, 8.0, 8.0);
  const QRectF needed = content.intersected(QRectF(rect()));
  return needed.isEmpty() || shown.adjusted(-1.0, -1.0, 1.0, 1.0).contains(needed);
}

void DrawingSheetView::settleLater() {
  if (m_drag == Drag::Pan || m_spaceMouse.moving()) {
    return; // after the motion: its end asks again
  }
  if (m_settleTimer == nullptr) {
    m_settleTimer = new QTimer(this);
    m_settleTimer->setSingleShot(true);
    m_settleTimer->setInterval(kPictureSettleMs);
    connect(m_settleTimer, &QTimer::timeout, this, [this] {
      if (m_sheetPainted && pictureMoved()) {
        m_sheetPainted = false;
        m_paintWhy = QStringLiteral("motion ended");
        update();
      }
    });
  }
  m_settleTimer->start();
}

bool DrawingSheetView::followsPointer() const {
  // A line's or a circle's rubber band, the line to where a view or an
  // annotation goes and its preview, a projected view's box beside its
  // parent.
  return m_placing || !m_picks.points.isEmpty() || m_pick == SheetPick::OutOfView;
}

void DrawingSheetView::logAnnotations() {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList parts;
  // Where a hole callout's arrow points, sheet mm (mitcad#2212: on the
  // side of the hole its text is on).
  QStringList arrows;
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (a.broken) {
      parts << QStringLiteral("%1 broken").arg(a.id);
    } else {
      // A page of the Notebook without its section's heading, the user's
      // words (mitcad#8137).
      parts << QStringLiteral("%1 = %2").arg(a.id).arg(a.label.isEmpty() || isNotebookPage(a) ? a.type : a.label);
    }
    if (isNotebookPage(a)) {
      arrows << QStringLiteral("Drawing page %1: frame %2 x %3 mm%4%5")
                    .arg(QString::number(a.id), QString::number(a.box.width(), 'f', 1),
                         QString::number(a.box.height(), 'f', 1),
                         a.json.value(QStringLiteral("overflows")).toBool() ? QStringLiteral(", does not fit") : QString(),
                         a.json.value(QStringLiteral("warning")).toString().isEmpty() ? QString()
                                                                                      : QStringLiteral(", marked"));
    }
    if (!a.broken && !a.arrow.isEmpty()) {
      arrows << QStringLiteral("Drawing hole callout %1 arrow at %2").arg(a.id).arg(arrowPlace(a.arrow.first()));
    }
    // A balloon's number, where it goes and where its leader ends, sheet
    // mm (mitcad#4659: its drag preview and its drop are compared with
    // it).
    if (!a.broken && a.type == QStringLiteral("balloon")) {
      QString number;
      QPointF at;
      QPointF tip;
      if (balloonParts(groupNamed(m_groups, QStringLiteral("A%1").arg(a.id)), &number, &at, &tip)) {
        arrows << QStringLiteral("Drawing balloon %1: number %2 at %3, leader to %4")
                      .arg(a.id)
                      .arg(number, sheetPlace(at), sheetPlace(tip));
      }
    }
    // Where a line is drawn and how many lines a hatch draws, sheet mm
    // (mitcad#3323: they follow the design).
    if (a.type == QStringLiteral("line") && !a.lines.isEmpty()) {
      const QLineF& l = a.lines.first();
      arrows << QStringLiteral("Drawing line %1 from %2,%3 to %4,%5")
                    .arg(a.id)
                    .arg(l.x1(), 0, 'f', 2)
                    .arg(l.y1(), 0, 'f', 2)
                    .arg(l.x2(), 0, 'f', 2)
                    .arg(l.y2(), 0, 'f', 2);
    } else if (a.type == QStringLiteral("arc") && a.arcRadius > 0.0) {
      // A drawn arc or circle about where it is now (mitcad#4685).
      constexpr double kTurn = 6.283185307179586;
      arrows << QStringLiteral("Drawing %1 %2 about %3,%4, radius %5")
                    .arg(a.arcTurn >= kTurn - 1e-6 ? QStringLiteral("circle") : QStringLiteral("arc"))
                    .arg(a.id)
                    .arg(a.arcCenter.x(), 0, 'f', 2)
                    .arg(a.arcCenter.y(), 0, 'f', 2)
                    .arg(a.arcRadius, 0, 'f', 2);
    } else if (a.type == QStringLiteral("hatch")) {
      arrows << QStringLiteral("Drawing hatch %1: %2 lines%3")
                    .arg(a.id)
                    .arg(a.lines.size())
                    .arg(a.broken ? QStringLiteral(", broken") : QString());
    }
    // A table's columns as drawn (mitcad#4758): in their order, each by its
    // key with its header, alignment and width (sheet mm), and its grid's
    // height, so that a UI test sees what Column Order, a column's fields,
    // Row Height and a border's drag changed.
    const QJsonObject grid = a.json.value(QStringLiteral("grid")).toObject();
    if (a.type == QStringLiteral("custom_table")) {
      // A custom table as drawn (mitcad#5430): its columns' widths and
      // alignments, its rows' heights, and each cell's text, alignment (its
      // own or its column's) and style, rows separated by " / ".
      const QJsonObject table = a.json.value(QStringLiteral("table")).toObject();
      const QJsonArray columns = table.value(QStringLiteral("columns")).toArray();
      const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
      QStringList widths;
      for (const QJsonValue& value : columns) {
        const QJsonObject column = value.toObject();
        widths << QStringLiteral("%1 %2").arg(
                      QString::number(column.value(QStringLiteral("width")).toDouble(), 'f', 1),
                      column.value(QStringLiteral("align")).toString(QStringLiteral("left")));
      }
      QStringList heights;
      QStringList cellRows;
      for (const QJsonValue& value : rows) {
        const QJsonObject row = value.toObject();
        heights << QString::number(row.value(QStringLiteral("height")).toDouble(), 'f', 1);
        const QJsonArray cells = row.value(QStringLiteral("cells")).toArray();
        QStringList shownCells;
        for (qsizetype i = 0; i < cells.size(); ++i) {
          const QJsonObject cell = cells.at(i).toObject();
          const QString columnAlign = columns.at(i).toObject().value(QStringLiteral("align")).toString(
              QStringLiteral("left"));
          const QJsonObject style = cell.value(QStringLiteral("style")).toObject();
          QStringList words;
          for (const char* face : {"bold", "italic", "underline"}) {
            if (style.value(QLatin1String(face)).toBool()) {
              words << QString::fromLatin1(face);
            }
          }
          shownCells << QStringLiteral("\"%1\" %2 %3")
                            .arg(cell.value(QStringLiteral("text")).toString(),
                                 cell.value(QStringLiteral("align")).toString(columnAlign),
                                 words.isEmpty() ? QStringLiteral("normal") : words.join(QLatin1Char(' ')));
        }
        cellRows << shownCells.join(QStringLiteral(" | "));
      }
      arrows << QStringLiteral("Drawing custom table %1: %2 x %3; columns %4; rows %5; cells %6")
                    .arg(QString::number(a.id), QString::number(rows.size()), QString::number(columns.size()),
                         widths.join(QStringLiteral(" | ")), heights.join(QStringLiteral(" | ")),
                         cellRows.join(QStringLiteral(" / ")));
    } else if (!a.broken && !grid.isEmpty()) {
      const QJsonArray x = grid.value(QStringLiteral("x")).toArray();
      const QJsonArray columns = a.json.value(QStringLiteral("columns")).toArray();
      const QJsonObject formats =
          a.json.value(QStringLiteral("table")).toObject().value(QStringLiteral("column_formats")).toObject();
      QHash<QString, QString> headers;
      for (const QJsonValue& value : a.json.value(QStringLiteral("available")).toArray()) {
        const QJsonObject column = value.toObject();
        headers.insert(column.value(QStringLiteral("column")).toString(),
                       column.value(QStringLiteral("header")).toString());
      }
      QStringList shown;
      for (qsizetype i = 0; i < columns.size(); ++i) {
        const QString key = columns.at(i).toString();
        const QString width = i + 1 < x.size()
                                  ? QString::number(x.at(i + 1).toDouble() - x.at(i).toDouble(), 'f', 1)
                                  : QStringLiteral("?");
        shown << QStringLiteral("%1 \"%2\" %3 %4")
                     .arg(key, headers.value(key, key),
                          formats.value(key).toObject().value(QStringLiteral("align")).toString(QStringLiteral("left")),
                          width);
      }
      // One pass of arg(), so that a typed header with a % in it stays as
      // it is.
      const double high = grid.value(QStringLiteral("top")).toDouble() - grid.value(QStringLiteral("bottom")).toDouble();
      arrows << QStringLiteral("Drawing table %1 columns: %2; %3 mm high")
                    .arg(QString::number(a.id), shown.join(QStringLiteral(" | ")), QString::number(high, 'f', 1));
      // Its header row's side and its headers' style (mitcad#5247), with
      // where its grid's bottom and top lie, so that a UI test sees Header
      // Row keep the grid's lower left corner and rows added grow it upward.
      const QJsonObject own = a.json.value(QStringLiteral("table")).toObject();
      const QJsonObject style = own.value(QStringLiteral("header_style")).toObject();
      QStringList letters;
      for (const QString& key : {QStringLiteral("bold"), QStringLiteral("italic"), QStringLiteral("underline")}) {
        if (style.value(key).toBool()) {
          letters << key;
        }
      }
      arrows << QStringLiteral("Drawing table %1 header drawn: row %2, %3; grid from %4 to %5 mm")
                    .arg(QString::number(a.id), own.value(QStringLiteral("header_row")).toString(QStringLiteral("top")),
                         letters.isEmpty() ? QStringLiteral("plain") : letters.join(QLatin1Char('+')),
                         QString::number(grid.value(QStringLiteral("bottom")).toDouble(), 'f', 1),
                         QString::number(grid.value(QStringLiteral("top")).toDouble(), 'f', 1));
      // Its title as drawn, none when cleared, and where its grid starts
      // (mitcad#5427: a cleared title leaves the grid where it was).
      const QString title = a.json.value(QStringLiteral("shown_title")).toString();
      arrows << QStringLiteral("Drawing table %1 title %2, its grid from %3 mm")
                    .arg(QString::number(a.id),
                         title.isEmpty() ? QStringLiteral("none") : QLatin1Char('"') + title + QLatin1Char('"'),
                         QString::number(grid.value(QStringLiteral("top")).toDouble(), 'f', 2));
      // Its box on the sheet (its title and grid) and where it is docked
      // (mitcad#5473), so that a UI test sees a table dropped on a snap of
      // the frame or the title block flush there.
      const QJsonArray tableBox = a.json.value(QStringLiteral("table_box")).toArray();
      if (tableBox.size() == 2) {
        const QJsonArray low = tableBox.at(0).toArray();
        const QJsonArray highCorner = tableBox.at(1).toArray();
        const QJsonObject dock = own.value(QStringLiteral("dock")).toObject();
        const QString docked = dock.isEmpty() ? QStringLiteral("free")
                                              : QStringLiteral("docked to %1 %2")
                                                    .arg(dock.value(QStringLiteral("outline")).toString(),
                                                         dock.value(QStringLiteral("at")).toString());
        arrows << QStringLiteral("Drawing table %1 box from %2,%3 to %4,%5 mm, %6")
                      .arg(QString::number(a.id), QString::number(low.at(0).toDouble(), 'f', 2),
                           QString::number(low.at(1).toDouble(), 'f', 2),
                           QString::number(highCorner.at(0).toDouble(), 'f', 2),
                           QString::number(highCorner.at(1).toDouble(), 'f', 2), docked);
      }
      // A split table's blocks side by side (mitcad#5522), the first
      // block's first: each block's left and right side and its bottom and
      // top, so that a UI test sees Split After Rows, Split Direction and
      // Split Gap (mm) on the sheet.
      const QJsonArray blocks = grid.value(QStringLiteral("blocks")).toArray();
      if (!blocks.isEmpty()) {
        QStringList spans;
        // Each block's column widths, in the table's column order
        // (mitcad#5596: a border dragged in any block widens the column in
        // every block).
        QStringList blockWidths;
        for (const QJsonValue& value : blocks) {
          const QJsonObject block = value.toObject();
          const QJsonArray bx = block.value(QStringLiteral("x")).toArray();
          spans << QStringLiteral("x %1 to %2, y %3 to %4")
                       .arg(QString::number(bx.isEmpty() ? 0.0 : bx.first().toDouble(), 'f', 1),
                            QString::number(bx.isEmpty() ? 0.0 : bx.last().toDouble(), 'f', 1),
                            QString::number(block.value(QStringLiteral("bottom")).toDouble(), 'f', 1),
                            QString::number(block.value(QStringLiteral("top")).toDouble(), 'f', 1));
          QStringList widths;
          for (qsizetype i = 0; i + 1 < bx.size(); ++i) {
            widths << QString::number(bx.at(i + 1).toDouble() - bx.at(i).toDouble(), 'f', 1);
          }
          blockWidths << QStringLiteral("Drawing table %1 block %2 widths: %3")
                             .arg(QString::number(a.id), QString::number(blockWidths.size() + 1),
                                  widths.join(QStringLiteral(" | ")));
        }
        arrows << QStringLiteral("Drawing table %1 split into %2 blocks: %3")
                      .arg(QString::number(a.id), QString::number(blocks.size()), spans.join(QStringLiteral("; ")));
        arrows << blockWidths;
      }
    }
  }
  const QString text = parts.join(QStringLiteral(" | "));
  const QString key = text + QLatin1Char('\n') + arrows.join(QLatin1Char('\n'));
  if (key == m_loggedAnnotations) {
    return;
  }
  m_loggedAnnotations = key;
  qDebug().noquote() << QStringLiteral("Drawing annotations drawn: %1").arg(text.isEmpty() ? QStringLiteral("none") : text);
  for (const QString& arrow : std::as_const(arrows)) {
    qDebug().noquote() << arrow;
  }
}

void DrawingSheetView::selectAnnotation(int id) {
  const int chosen = annotation(id) != nullptr ? id : 0;
  // A side of a drawn rectangle (mitcad#5357): the whole rectangle, its
  // four sides, a handle on each corner.
  if (const QList<int> sides = rectangleSides(chosen); !sides.isEmpty()) {
    if (selectedRectangle() == sides) {
      return;
    }
    m_selected = 0;
    m_moreViews.clear();
    m_selectedAnnotation = sides.first();
    m_moreAnnotations = sides.mid(1);
    QStringList handles;
    for (const QPointF& corner : cornersOf(sides)) {
      handles << QStringLiteral("%1,%2").arg(corner.x(), 0, 'f', 1).arg(corner.y(), 0, 'f', 1);
    }
    qDebug().noquote() << QStringLiteral("Drawing rectangle %1 selected, corner handles at %2")
                              .arg(sides.first())
                              .arg(handles.join(QStringLiteral(" and ")));
    logSelection();
    emit annotationSelected(m_selectedAnnotation);
    update();
    return;
  }
  // One item selected: the others Ctrl+click added go.
  const bool several = !m_moreViews.isEmpty() || !m_moreAnnotations.isEmpty();
  m_moreViews.clear();
  m_moreAnnotations.clear();
  if (chosen == m_selectedAnnotation && !several) {
    return;
  }
  m_selectedAnnotation = chosen;
  if (chosen != 0) {
    // One selection: the view's goes.
    m_selected = 0;
    qDebug().noquote() << QStringLiteral("Drawing annotation %1 selected").arg(chosen);
    // A drawn line or arc (mitcad#5003): marked along itself, its ends'
    // handles where they are drawn; a circle's centre and quadrant grips
    // (mitcad#5357).
    const QVector<QPointF> ends = sketchGrips(*annotation(chosen));
    if (!ends.isEmpty()) {
      QStringList handles;
      for (qsizetype i = ends.size() == 3 ? 1 : 0; i < ends.size(); ++i) {
        handles << QStringLiteral("%1,%2").arg(ends[i].x(), 0, 'f', 1).arg(ends[i].y(), 0, 'f', 1);
      }
      qDebug().noquote() << QStringLiteral("Drawing annotation %1 marked along its path, handles at %2")
                                .arg(chosen)
                                .arg(handles.join(QStringLiteral(" and ")));
    }
  }
  emit annotationSelected(chosen);
  update();
}

void DrawingSheetView::setTableColumn(int annotation, const QString& column) {
  m_tableColumnAnnotation = column.isEmpty() ? 0 : annotation;
  m_tableColumn = column;
  // The selected column's border's place for UI tests (mitcad#4758).
  logPlaces();
}

void DrawingSheetView::setTableRow(int annotation, int row) {
  m_tableRowAnnotation = row < 0 ? 0 : annotation;
  m_tableRow = row;
  logPlaces();
}

bool DrawingSheetView::tableRowBorder(TableBorder* border) const {
  if (m_tableRowAnnotation == 0 || m_tableRowAnnotation != m_selectedAnnotation || selectionSize() != 1 ||
      m_tableRow < 0) {
    return false;
  }
  const SheetAnnotation* table = annotation(m_tableRowAnnotation);
  if (table == nullptr || table->broken) {
    return false;
  }
  const QJsonObject grid = table->json.value(QStringLiteral("grid")).toObject();
  const QJsonArray x = grid.value(QStringLiteral("x")).toArray();
  const QJsonArray y = grid.value(QStringLiteral("y")).toArray();
  if (x.size() < 2 || m_tableRow + 1 >= y.size()) {
    return false;
  }
  TableBorder found;
  found.left = x.first().toDouble();
  found.right = x.last().toDouble();
  found.top = y.at(m_tableRow).toDouble();
  found.bottom = y.at(m_tableRow + 1).toDouble();
  *border = found;
  return true;
}

bool DrawingSheetView::tableRowBorderAt(const QPointF& sheet, TableBorder* border) const {
  TableBorder found;
  if (!tableRowBorder(&found)) {
    return false;
  }
  // Within a few pixels of the row's lower border, along the table's width.
  const double reach = std::max(0.8, 4.0 / m_zoom);
  if (std::abs(sheet.y() - found.bottom) > reach || sheet.x() < found.left - reach || sheet.x() > found.right + reach) {
    return false;
  }
  *border = found;
  return true;
}

bool DrawingSheetView::noteBox(TableBorder* box, bool* right) const {
  const SheetAnnotation* note = selectionSize() == 1 ? annotation(m_selectedAnnotation) : nullptr;
  if (note == nullptr || note->broken || note->lines.isEmpty()) {
    return false;
  }
  const QRectF text = boxOf(note->json.value(QStringLiteral("text_box")));
  if (text.isEmpty()) {
    return false;
  }
  box->left = text.left();
  box->right = text.right();
  box->bottom = std::min(text.top(), text.bottom());
  box->top = std::max(text.top(), text.bottom());
  // Its leader, its first line, starts at the arrow.
  *right = note->lines.first().p1().x() <= box->left;
  return true;
}

bool DrawingSheetView::noteEdgeAt(const QPointF& sheet, TableBorder* box, bool* right) const {
  TableBorder found;
  bool outer = true;
  if (!noteBox(&found, &outer)) {
    return false;
  }
  const double reach = std::max(0.8, 4.0 / m_zoom);
  if (std::abs(sheet.x() - (outer ? found.right : found.left)) > reach || sheet.y() > found.top + reach ||
      sheet.y() < found.bottom - reach) {
    return false;
  }
  *box = found;
  *right = outer;
  return true;
}

QRectF DrawingSheetView::pageFrame() const {
  const SheetAnnotation* page = selectionSize() == 1 ? annotation(m_selectedAnnotation) : nullptr;
  return page != nullptr && isNotebookPage(*page) ? page->box : QRectF();
}

bool DrawingSheetView::pageFrameAt(const QPointF& sheet, bool* right, bool* lower) const {
  const QRectF frame = pageFrame();
  if (frame.isNull()) {
    return false;
  }
  // On the sheet y points up: the lower edge is the box's top().
  const double reach = std::max(0.8, kHandlePixels / m_zoom);
  if (!frame.adjusted(-reach, -reach, reach, reach).contains(sheet)) {
    return false;
  }
  *right = std::abs(sheet.x() - frame.right()) <= reach;
  *lower = std::abs(sheet.y() - frame.top()) <= reach;
  return *right || *lower;
}

QRectF DrawingSheetView::draggedFrame() const {
  QRectF frame = m_dragFrame;
  if (m_dragRight) {
    frame.setRight(std::max(frame.left() + kPageFrameLeast, frame.right() + m_dragOffset.x()));
  }
  if (m_dragLower) {
    frame.setTop(std::min(frame.bottom() - kPageFrameLeast, frame.top() + m_dragOffset.y()));
  }
  return frame;
}

void DrawingSheetView::markPrivateAreas() {
  QVariantList areas;
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (isNotebookPage(a) && !a.box.isNull()) {
      areas.append(QRectF(toWidget(a.box.bottomLeft()), toWidget(a.box.topRight()))
                       .normalized()
                       .toAlignedRect()
                       .adjusted(-2, -2, 2, 2));
    }
  }
  if (property(agent::kPrivateAreas).toList() != areas) {
    setProperty(agent::kPrivateAreas, areas);
  }
}

bool DrawingSheetView::customTableCell(const SheetAnnotation& table, const QPointF& sheet, int* row, int* column) {
  if (table.type != QStringLiteral("custom_table")) {
    return false;
  }
  const QJsonObject grid = table.json.value(QStringLiteral("grid")).toObject();
  const QJsonArray x = grid.value(QStringLiteral("x")).toArray();
  const QJsonArray y = grid.value(QStringLiteral("y")).toArray();
  int foundColumn = -1;
  for (qsizetype i = 0; i + 1 < x.size(); ++i) {
    if (sheet.x() >= x.at(i).toDouble() && sheet.x() <= x.at(i + 1).toDouble()) {
      foundColumn = static_cast<int>(i);
      break;
    }
  }
  int foundRow = -1;
  // Rows from the top down: y falls.
  for (qsizetype i = 0; i + 1 < y.size(); ++i) {
    if (sheet.y() <= y.at(i).toDouble() && sheet.y() >= y.at(i + 1).toDouble()) {
      foundRow = static_cast<int>(i);
      break;
    }
  }
  if (foundRow < 0 || foundColumn < 0) {
    return false;
  }
  *row = foundRow;
  *column = foundColumn;
  return true;
}

void DrawingSheetView::editTableCell(int id, int row, int column) {
  const SheetAnnotation* table = annotation(id);
  if (table == nullptr) {
    return;
  }
  const QJsonObject grid = table->json.value(QStringLiteral("grid")).toObject();
  const QJsonArray x = grid.value(QStringLiteral("x")).toArray();
  const QJsonArray y = grid.value(QStringLiteral("y")).toArray();
  if (column + 1 >= x.size() || row + 1 >= y.size()) {
    return;
  }
  const QJsonObject cell = table->json.value(QStringLiteral("table"))
                               .toObject()
                               .value(QStringLiteral("rows"))
                               .toArray()
                               .at(row)
                               .toObject()
                               .value(QStringLiteral("cells"))
                               .toArray()
                               .at(column)
                               .toObject();
  const QString before = cell.value(QStringLiteral("text")).toString();
  const QRectF box = QRectF(QPointF(x.at(column).toDouble(), y.at(row).toDouble()),
                            QPointF(x.at(column + 1).toDouble(), y.at(row + 1).toDouble()))
                         .normalized();
  openCellEditor(box, before, [this, id, row, column](const QString& text) {
    qDebug().noquote() << QStringLiteral("Drawing table %1 cell %2,%3 typed: %4")
                              .arg(id)
                              .arg(row + 1)
                              .arg(column + 1)
                              .arg(text);
    emit tableCellTyped(id, row, column, text);
  });
  qDebug().noquote() << QStringLiteral("Drawing table %1 cell %2,%3 edited in place").arg(id).arg(row + 1).arg(column + 1);
}

void DrawingSheetView::openCellEditor(const QRectF& cell, const QString& before,
                                      const std::function<void(const QString&)>& typed) {
  if (m_cellEditor) {
    m_cellEditor->deleteLater();
  }
  // Over the cell, as high as a line at least.
  const QRectF box = QRectF(toWidget(cell.topLeft()), toWidget(cell.bottomRight())).normalized();
  auto* editor = new QLineEdit(before, this);
  editor->setObjectName(QStringLiteral("drawingTableCellEditor"));
  //: %1 a key's name: "Esc leaves the cell as it was".
  editor->setToolTip(tr("The cell's text: Enter keeps it, %1 leaves the cell as it was")
                         .arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  const int height = std::max(static_cast<int>(std::lround(box.height())), editor->sizeHint().height());
  editor->setGeometry(static_cast<int>(std::lround(box.left())),
                      static_cast<int>(std::lround(box.center().y())) - height / 2,
                      std::max(static_cast<int>(std::lround(box.width())), 60), height);
  editor->selectAll();
  m_cellEditor = editor;
  // Kept once: Enter, or the field left; Esc closes it without the text.
  auto kept = std::make_shared<bool>(false);
  const auto keep = [this, editor, kept, typed, before] {
    if (*kept) {
      return;
    }
    *kept = true;
    const QString text = editor->text();
    editor->deleteLater();
    if (text != before) {
      typed(text);
    }
    setFocus(Qt::OtherFocusReason);
  };
  connect(editor, &QLineEdit::editingFinished, this, keep);
  auto* escape = new QAction(editor);
  escape->setShortcut(QKeySequence(Qt::Key_Escape));
  escape->setShortcutContext(Qt::WidgetShortcut);
  editor->addAction(escape);
  connect(escape, &QAction::triggered, this, [this, editor, kept] {
    *kept = true;
    editor->deleteLater();
    setFocus(Qt::OtherFocusReason);
  });
  editor->show();
  editor->setFocus(Qt::OtherFocusReason);
}

QJsonObject DrawingSheetView::inspectionCell(const SheetAnnotation& table, const QPointF& sheet) {
  if (table.type != QStringLiteral("inspection_table")) {
    return {};
  }
  for (const QJsonValue& value : table.json.value(QStringLiteral("typed_cells")).toArray()) {
    const QJsonObject cell = value.toObject();
    if (boxOf(cell.value(QStringLiteral("box"))).contains(sheet)) {
      return cell;
    }
  }
  return {};
}

void DrawingSheetView::editInspectionCell(int id, const QJsonObject& cell) {
  const int balloon = cell.value(QStringLiteral("balloon")).toInt();
  const QString column = cell.value(QStringLiteral("column")).toString();
  const QString where = QStringLiteral("item %1 %2").arg(cell.value(QStringLiteral("item")).toInt()).arg(column);
  openCellEditor(boxOf(cell.value(QStringLiteral("box"))), cell.value(QStringLiteral("text")).toString(),
                 [this, id, balloon, column, where](const QString& text) {
                   qDebug().noquote() << QStringLiteral("Drawing inspection table %1 %2 typed: %3")
                                             .arg(QString::number(id), where, text);
                   emit inspectionCellTyped(balloon, column, text);
                 });
  qDebug().noquote() << QStringLiteral("Drawing inspection table %1 %2 edited in place")
                            .arg(QString::number(id), where);
}

int DrawingSheetView::inspectionItemAt(const QPointF& sheet) const {
  const SheetAnnotation* shown = annotation(annotationAt(sheet));
  if (shown == nullptr) {
    return 0;
  }
  if (shown->type == QStringLiteral("inspection_balloon") || shown->type == QStringLiteral("fiducial")) {
    return shown->json.value(QStringLiteral("item")).toInt();
  }
  if (shown->type == QStringLiteral("inspection_table")) {
    for (const QJsonValue& value : shown->json.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = value.toObject();
      if (boxOf(item.value(QStringLiteral("box"))).contains(sheet)) {
        return item.value(QStringLiteral("item")).toInt();
      }
    }
  }
  return 0;
}

bool DrawingSheetView::tableBorderAt(const QPointF& sheet, TableBorder* border) const {
  // Within a few pixels of the border, along the grid's height, in any
  // block of a split table (mitcad#5522): the width dragged is the
  // column's in every block.
  const double reach = std::max(0.8, 4.0 / m_zoom);
  for (const TableBorder& found : tableBorders()) {
    if (std::abs(sheet.x() - found.right) > reach || sheet.y() > found.top + reach || sheet.y() < found.bottom - reach) {
      continue;
    }
    *border = found;
    return true;
  }
  return false;
}

bool DrawingSheetView::tableBorder(TableBorder* border) const {
  const QList<TableBorder> borders = tableBorders();
  if (borders.isEmpty()) {
    return false;
  }
  *border = borders.first();
  return true;
}

QList<DrawingSheetView::TableBorder> DrawingSheetView::tableBorders() const {
  QList<TableBorder> out;
  if (m_tableColumnAnnotation == 0 || m_tableColumnAnnotation != m_selectedAnnotation || selectionSize() != 1) {
    return out;
  }
  const SheetAnnotation* table = annotation(m_tableColumnAnnotation);
  if (table == nullptr || table->broken) {
    return out;
  }
  const QJsonArray columns = table->json.value(QStringLiteral("columns")).toArray();
  const QJsonObject grid = table->json.value(QStringLiteral("grid")).toObject();
  qsizetype index = -1;
  for (qsizetype i = 0; i < columns.size(); ++i) {
    if (columns.at(i).toString() == m_tableColumn) {
      index = i;
    }
  }
  if (index < 0) {
    return out;
  }
  // A split table's blocks (mitcad#5522), else its one grid.
  QJsonArray blocks = grid.value(QStringLiteral("blocks")).toArray();
  if (blocks.isEmpty()) {
    blocks.append(grid);
  }
  for (const QJsonValue& value : std::as_const(blocks)) {
    const QJsonObject block = value.toObject();
    const QJsonArray x = block.value(QStringLiteral("x")).toArray();
    if (index + 1 >= x.size()) {
      continue;
    }
    TableBorder found;
    found.left = x.at(index).toDouble();
    found.right = x.at(index + 1).toDouble();
    found.top = block.value(QStringLiteral("top")).toDouble();
    found.bottom = block.value(QStringLiteral("bottom")).toDouble();
    out << found;
  }
  return out;
}

QList<int> DrawingSheetView::selectedViews() const {
  QList<int> out;
  if (m_selected != 0) {
    out << m_selected;
  }
  return out + m_moreViews;
}

QList<int> DrawingSheetView::selectedAnnotations() const {
  QList<int> out;
  if (m_selectedAnnotation != 0) {
    out << m_selectedAnnotation;
  }
  return out + m_moreAnnotations;
}

int DrawingSheetView::selectionSize() const {
  return static_cast<int>(selectedViews().size() + selectedAnnotations().size());
}

bool DrawingSheetView::isSelectedView(int id) const { return id != 0 && (id == m_selected || m_moreViews.contains(id)); }

bool DrawingSheetView::isSelectedAnnotation(int id) const {
  return id != 0 && (id == m_selectedAnnotation || m_moreAnnotations.contains(id));
}

void DrawingSheetView::clearSelection() {
  if (selectionSize() == 0) {
    return;
  }
  m_moreViews.clear();
  m_moreAnnotations.clear();
  m_selected = 0;
  m_selectedAnnotation = 0;
  emit selectionChanged();
  update();
}

void DrawingSheetView::selectItems(const QList<int>& views, const QList<int>& annotations, bool add) {
  if (!add) {
    m_moreViews.clear();
    m_moreAnnotations.clear();
    m_selected = 0;
    m_selectedAnnotation = 0;
  }
  for (const int id : views) {
    if (view(id) == nullptr || isSelectedView(id)) {
      continue;
    }
    if (selectionSize() == 0) {
      m_selected = id;
    } else {
      m_moreViews.append(id);
    }
  }
  for (const int id : annotations) {
    if (annotation(id) == nullptr || isSelectedAnnotation(id)) {
      continue;
    }
    if (selectionSize() == 0) {
      m_selectedAnnotation = id;
    } else {
      m_moreAnnotations.append(id);
    }
  }
  logSelection();
  emit selectionChanged();
  update();
}

void DrawingSheetView::finishBox(const QPointF& to) {
  const QRectF box = QRectF(m_dragFrom, to).normalized();
  // From left to right a window: what lies inside it; from right to left
  // also what it crosses (the 3D view's rule, the user guide's Selection).
  const bool crossing = to.x() < m_dragFrom.x();
  const auto taken = [&box, crossing](const QRectF& item) {
    // A straight line's box has no height or no width: a little of both,
    // so that a crossing window meets it and a window holds it
    // (QRectF::contains and intersects are false for a rectangle without
    // height or width, mitcad#3893).
    const QRectF around = item.normalized().adjusted(-1e-3, -1e-3, 1e-3, 1e-3);
    return crossing ? box.intersects(around) : box.contains(around);
  };
  QList<int> views;
  for (const SheetView& v : std::as_const(m_views)) {
    if ((v.box.width() > 0.0 || v.box.height() > 0.0) && taken(v.box)) {
      views << v.id;
    }
  }
  QList<int> annotations;
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if ((a.box.width() > 0.0 || a.box.height() > 0.0) && taken(a.box)) {
      annotations << a.id;
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing box selection: %1, %2 items")
                            .arg(crossing ? QStringLiteral("crossing") : QStringLiteral("window"))
                            .arg(views.size() + annotations.size());
  // An empty box clears what was selected (as a click on the blank sheet),
  // unless it adds.
  if (views.isEmpty() && annotations.isEmpty()) {
    if (!m_boxAdds) {
      clearSelection();
    }
    return;
  }
  selectItems(views, annotations, m_boxAdds);
}

void DrawingSheetView::toggleSelected(int viewId, int note) {
  if (note != 0) {
    // A side of a drawn rectangle (mitcad#5357): its four sides together.
    QList<int> sides = rectangleSides(note);
    if (sides.isEmpty()) {
      sides << note;
    }
    const bool taken = isSelectedAnnotation(note);
    for (const int side : std::as_const(sides)) {
      if (taken) {
        if (side == m_selectedAnnotation) {
          m_selectedAnnotation = 0;
        } else {
          m_moreAnnotations.removeOne(side);
        }
      } else if (!isSelectedAnnotation(side)) {
        if (selectionSize() == 0) {
          m_selectedAnnotation = side;
        } else {
          m_moreAnnotations.append(side);
        }
      }
    }
  } else if (viewId != 0) {
    if (viewId == m_selected) {
      m_selected = 0;
    } else if (!m_moreViews.removeOne(viewId)) {
      if (selectionSize() == 0) {
        m_selected = viewId;
      } else {
        m_moreViews.append(viewId);
      }
    }
  } else {
    return;
  }
  // The first one taken out: another is the first (the panel's).
  if (m_selected == 0 && m_selectedAnnotation == 0) {
    if (!m_moreViews.isEmpty()) {
      m_selected = m_moreViews.takeFirst();
    } else if (!m_moreAnnotations.isEmpty()) {
      m_selectedAnnotation = m_moreAnnotations.takeFirst();
    }
  }
  logSelection();
  emit selectionChanged();
  update();
}

void DrawingSheetView::logSelection() {
  QStringList items;
  for (const int id : selectedViews()) {
    items << QStringLiteral("view %1").arg(id);
  }
  for (const int id : selectedAnnotations()) {
    items << QStringLiteral("annotation %1").arg(id);
  }
  qDebug().noquote() << QStringLiteral("Drawing selection: %1")
                            .arg(items.isEmpty() ? QStringLiteral("nothing") : items.join(QStringLiteral(", ")));
}

const SheetAnnotation* DrawingSheetView::annotation(int id) const {
  for (const SheetAnnotation& a : m_annotations) {
    if (a.id == id && id != 0) {
      return &a;
    }
  }
  return nullptr;
}

int DrawingSheetView::annotationAt(const QPointF& sheet) const {
  // Near its lines or texts: 4 pixels, 0.8 mm of paper at least.
  const double reach = std::max(0.8, 4.0 / m_zoom);
  // A click that selects takes an annotation anywhere in its blocks too
  // (mitcad#7454), after whatever another one draws there. A tool's takes
  // what is drawn, and a cell that takes a text as if it were drawn.
  const bool selects = m_pick == SheetPick::None;
  int best = 0;
  bool bestInBlock = false;
  double nearest = 0.0;
  double area = 0.0;
  for (const SheetAnnotation& a : m_annotations) {
    double gap = annotationGap(a, sheet, reach);
    double size = a.box.width() * a.box.height();
    bool inBlock = false;
    if (selects ? gap < 0.0 : hasTypedCells(a.type)) {
      for (const QPolygonF& block : a.blocks) {
        if (block.containsPoint(sheet, Qt::OddEvenFill)) {
          const QRectF around = block.boundingRect();
          gap = 0.0;
          size = around.width() * around.height();
          inBlock = selects;
          break;
        }
      }
    }
    if (gap < 0.0) {
      continue;
    }
    const bool nearer = inBlock != bestInBlock
                            ? bestInBlock
                            : gap < nearest - 1e-9 || (gap <= nearest + 1e-9 && size < area);
    if (best == 0 || nearer) {
      best = a.id;
      bestInBlock = inBlock;
      nearest = gap;
      area = size;
    }
  }
  return best;
}

const SheetAnnotation* DrawingSheetView::modelItemAt(const QPointF& sheet) const {
  // As near as annotationAt takes one of the drawing's own.
  const double reach = std::max(0.8, 4.0 / m_zoom);
  const SheetAnnotation* best = nullptr;
  double nearest = 0.0;
  for (const SheetAnnotation& a : m_modelItems) {
    const double gap = annotationGap(a, sheet, reach);
    if (gap >= 0.0 && (best == nullptr || gap < nearest)) {
      best = &a;
      nearest = gap;
    }
  }
  return best;
}

QPen DrawingSheetView::sheetPen(const QJsonObject& pens, const QString& name, double zoom, bool centerMark,
                                double dashScale) {
  QPen pen = penOf(pens, name, dashScale);
  const double own = pen.widthF();
  double minimumPixels = 1.0;
  if (centerMark) {
    // Keep a center mark's weight relative to its outline when the outline
    // reaches its one-pixel minimum (mitcad#4258).
    const double outline = pens.value(QStringLiteral("thick")).toObject().value(QStringLiteral("width")).toDouble(0.35);
    if (own > 0.0 && own < outline) {
      minimumPixels = own / outline;
    }
  }
  const double width = zoom > 0.0 ? std::max(own, minimumPixels / zoom) : own;
  if (width <= own) {
    return pen;
  }
  pen.setWidthF(width);
  if (pen.style() != Qt::CustomDashLine) {
    return pen;
  }
  // The pattern in sheet mm (penOf gives it in widths of the pen's own
  // width). Qt's dashes are in widths of the pen it paints with, and its
  // round caps reach half a width past each dash's ends: kept in widths of
  // the own width, a widened pen's dashes grew with it, longer the farther
  // out the sheet was zoomed (mitcad#2477). Each dash is shortened by what
  // its caps reach farther and moved by half of that, its gaps lengthened
  // as much.
  QVector<qreal> pattern = pen.dashPattern();
  for (qreal& d : pattern) {
    d *= own;
  }
  const int count = static_cast<int>(pattern.size());
  if (count < 2 || count % 2 != 0) {
    return pen;
  }
  const double grown = width - own;
  // A dash no shorter than this (mm); Qt paints a dash of almost no length
  // as its caps alone, a dot.
  constexpr double kLeast = 1e-4;
  QVector<qreal> shortened(count / 2);
  for (int i = 0; i < count; i += 2) {
    shortened[i / 2] = pattern[i] - std::max(pattern[i] - grown, kLeast);
  }
  QVector<qreal> dashes(count);
  double period = 0.0;
  for (int i = 0; i < count; i += 2) {
    const double before = shortened[i / 2];
    const double after = shortened[((i + 2) % count) / 2];
    dashes[i] = pattern[i] - before;
    dashes[i + 1] = pattern[i + 1] + before / 2.0 + after / 2.0;
    period += pattern[i] + pattern[i + 1];
  }
  for (qreal& d : dashes) {
    d /= width;
  }
  pen.setDashPattern(dashes);
  // The line's start is half the first dash's shortening before the
  // pattern's start: an offset of a period less that (Qt's offset runs
  // into the pattern).
  pen.setDashOffset((period - shortened[0] / 2.0) / width);
  return pen;
}

double DrawingSheetView::markWidth(const QJsonObject& item, bool picked) const {
  const double least = picked ? kPickMarkWidth : kHoverMarkWidth;
  const QString pen = item.value(QStringLiteral("pen")).toString();
  if (pen.isEmpty()) {
    return least;
  }
  // As paintItems draws the line: at least a pixel wide.
  const double drawn = std::max(penOf(m_pens, pen).widthF() * m_zoom, 1.0);
  return std::max(least, drawn + 2.0 * kMarkMargin);
}

void DrawingSheetView::setPickMarks(const QJsonArray& items) {
  m_pickMarks = items;
  update();
}

void DrawingSheetView::setHoverMarks(const QJsonArray& items) {
  if (items == m_hoverMarks) {
    return;
  }
  m_hoverMarks = items;
  // The corner (or centre) under the pointer, marked (mitcad#1338).
  QString marker;
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    if (item.contains(QStringLiteral("point"))) {
      const QPointF at = pointOf(item.value(QStringLiteral("point")));
      marker = QStringLiteral("Drawing corner marker at %1,%2, radius %3 px, filled")
                   .arg(at.x(), 0, 'f', 1)
                   .arg(at.y(), 0, 'f', 1)
                   .arg(kCornerMarkerRadius, 0, 'f', 1);
      break;
    }
  }
  if (marker != m_loggedMarker) {
    m_loggedMarker = marker;
    if (!marker.isEmpty()) {
      qDebug().noquote() << marker;
    }
  }
  update();
}

void DrawingSheetView::setCornerDots(const QVector<QPointF>& points, double radius) {
  if (points == m_cornerDots && (points.isEmpty() || radius == m_cornerDotRadius)) {
    return;
  }
  m_cornerDots = points;
  m_cornerDotRadius = radius;
  qDebug().noquote() << (points.isEmpty() ? QStringLiteral("Drawing corner dots: none")
                                          : QStringLiteral("Drawing corner dots: %1, radius %2 px")
                                                .arg(points.size())
                                                .arg(radius, 0, 'f', 1));
  update();
}

void DrawingSheetView::setPlacingPreview(const QString& kind, const QVector<QPointF>& points,
                                         const QPointF& direction) {
  m_previewKind = kind;
  m_previewPoints = points;
  m_previewDirection = direction;
  if (!kind.isEmpty()) {
    logPreview(kind);
  }
  update();
}

void DrawingSheetView::setPlacingLabel(const QString& label, std::optional<QPointF> at) {
  if (label == m_previewLabel && at == m_previewLabelAt) {
    return;
  }
  m_previewLabelAt = at;
  if (label == m_previewLabel) {
    update();
    return;
  }
  m_previewLabel = label;
  if (!label.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing preview value: %1").arg(label);
  }
  update();
}

void DrawingSheetView::setHoverWords(const QString& words) {
  if (words == m_hoverWords) {
    return;
  }
  m_hoverWords = words;
  qDebug().noquote() << QStringLiteral("Drawing hover words: %1")
                            .arg(words.isEmpty() ? QStringLiteral("none") : words);
  update();
}

void DrawingSheetView::showUpdating(const QList<int>& viewIds, double factor) {
  const double k = std::isfinite(factor) && factor > 0.0 ? factor : 1.0;
  QStringList ids;
  for (const int id : viewIds) {
    if (view(id) != nullptr) {
      m_updating.insert(id, k);
      ids << QString::number(id);
    }
  }
  if (ids.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing views updating: %1 by %2")
                            .arg(ids.join(QStringLiteral(", ")))
                            .arg(k, 0, 'g', 6);
  sheetMoved();
}

void DrawingSheetView::clearUpdating() {
  if (m_updating.isEmpty()) {
    return;
  }
  m_updating.clear();
  qDebug().noquote() << QStringLiteral("Drawing views updating: none");
  sheetMoved();
}

void DrawingSheetView::setBusyNote(const QString& text) {
  if (text == m_busyNote) {
    return;
  }
  m_busyNote = text;
  qDebug().noquote() << QStringLiteral("Drawing note: %1").arg(text.isEmpty() ? QStringLiteral("none") : text);
  update();
}

void DrawingSheetView::setPicksWhilePlacing(bool on) { m_picksWhilePlacing = on; }

void DrawingSheetView::setPlaceSnaps(bool on) { m_placeSnaps = on; }

void DrawingSheetView::setEdgeLine(std::function<std::optional<QLineF>(int view, const QPointF& at)> edge) {
  m_edgeLine = std::move(edge);
}

void DrawingSheetView::setPointSnap(std::function<std::optional<QPointF>(int view, const QPointF& at)> snap) {
  m_pointSnap = std::move(snap);
}

void DrawingSheetView::setPickHold(std::function<bool(int view, const QPointF& at, const QPoint& pointer)> hold) {
  m_pickHold = std::move(hold);
}

void DrawingSheetView::setToolMenu(std::function<bool(int view, const QPointF& at, const QPoint& global)> menu) {
  m_toolMenu = std::move(menu);
}

void DrawingSheetView::setMiddleClick(std::function<bool()> click) { m_middleClick = std::move(click); }

void DrawingSheetView::armHold(const QPointF& position) {
  disarmHold();
  // An annotation tool's picks, and the placing click that may still pick.
  if (!m_pickHold || m_pick != SheetPick::Picks || (m_placing && !m_picksWhilePlacing)) {
    return;
  }
  if (m_holdTimer == nullptr) {
    m_holdTimer = new QTimer(this);
    m_holdTimer->setSingleShot(true);
    m_holdTimer->setInterval(kPickListHoldMs);
    connect(m_holdTimer, &QTimer::timeout, this, &DrawingSheetView::holdStill);
  }
  m_holdAt = position;
  m_holdArmed = true;
  m_holdTimer->start();
}

void DrawingSheetView::disarmHold() {
  m_holdArmed = false;
  if (m_holdTimer != nullptr) {
    m_holdTimer->stop();
  }
}

void DrawingSheetView::holdStill() {
  if (!m_holdArmed || !m_pickHold) {
    return;
  }
  m_holdArmed = false;
  const QPointF at = toSheet(m_holdAt);
  if (m_pickHold(viewAt(at), at, m_holdAt.toPoint())) {
    m_holdTaken = true;
    update();
  }
}

bool DrawingSheetView::asksHover() const {
  // An annotation tool's picks (and, mitcad#1272, while one pick of the
  // Dimension tool's Auto is placed); a line's, an arc's, a circle's or a
  // rectangle's snapping clicks (mitcad#4685); a section's line's or a
  // break's (mitcad#1362), until it is placed. Text's and a table's place
  // click, which snaps to what is drawn on the sheet (mitcad#5682).
  // Auxiliary View's straight edge before its first click (mitcad#5970).
  return (m_pick == SheetPick::Picks && (!m_placing || m_picksWhilePlacing)) || drawsOutside(m_pick) ||
         (m_pick == SheetPick::Line && !m_placing) || asksPlaceHover() ||
         (m_pick == SheetPick::EdgeThenPlace && !m_placing);
}

bool DrawingSheetView::asksPlaceHover() const {
  return m_placeSnaps && (m_pick == SheetPick::Point || (m_pick == SheetPick::ViewThenPlace && m_placing));
}

QPointF DrawingSheetView::lineEnd(const QPointF& at, const std::optional<QPointF>& snap, bool freely,
                                  double* angle) const {
  if (angle != nullptr) {
    *angle = -1.0;
  }
  if (freely) {
    return at;
  }
  // A point first (mitcad#1362): it wins over the angle.
  if (snap) {
    return *snap;
  }
  // A section's second click (a break's sides stand alone), and each next
  // corner of a line of more than one leg from the one before it
  // (mitcad#3954).
  // Along the straight edge under its first click, or the last one the
  // pointer passed over, or square to it (mitcad#6983); an offset section's
  // later legs along its first or square to it, as the model squares them.
  if (m_pick == SheetPick::Line && m_place && !m_picks.points.isEmpty()) {
    std::optional<double> along = m_edgeDirection;
    if (along && m_lineSquared && m_picks.points.size() > 1) {
      constexpr double kDegrees = 57.29577951308232; // 180 / pi
      const QPointF leg = m_picks.points[1] - m_picks.points[0];
      along = std::atan2(leg.y(), leg.x()) * kDegrees;
    }
    if (const std::optional<LineAngleSnap> turned = snapLineAngleAlong(m_picks.points.last(), at, along)) {
      if (angle != nullptr) {
        *angle = turned->angle;
      }
      return turned->to;
    }
  }
  // Line's second end drawn in a view (mitcad#5003): from its first, onto
  // 0°, 45°, 90° or a multiple, or along the last straight edge the
  // pointer passed over or square to it.
  if (m_pick == SheetPick::Segment && m_segmentAngles && m_picks.view != 0 && m_picks.points.size() == 1) {
    if (const std::optional<LineAngleSnap> turned =
            snapLineAngleAlong(m_picks.points.first(), at, m_edgeDirection)) {
      if (angle != nullptr) {
        *angle = turned->angle;
      }
      return turned->to;
    }
  }
  return at;
}

std::optional<QPointF> DrawingSheetView::hoverPoint() const {
  for (const QJsonValue& value : m_hoverMarks) {
    const QJsonObject item = value.toObject();
    if (item.contains(QStringLiteral("point"))) {
      return pointOf(item.value(QStringLiteral("point")));
    }
  }
  return std::nullopt;
}

void DrawingSheetView::setPlacingSnap(bool snapped, const QPointF& at, const QString& hint) {
  if (snapped == m_snapped && at == m_snapAt && hint == m_snapHint) {
    return;
  }
  m_snapped = snapped;
  m_snapAt = at;
  m_snapHint = snapped ? hint : QString();
  update();
}

void DrawingSheetView::setDragSnap(bool snapped, const QPointF& delta, const QString& hint, const QJsonObject& preview) {
  if (!draggedAlone()) {
    return;
  }
  setDraggedCallout(preview);
  logBalloonPreview(snapped, delta);
  if (snapped == m_dragSnapped && delta == m_dragSnap && hint == m_snapHint) {
    return;
  }
  m_dragSnapped = snapped;
  m_dragSnap = delta;
  m_snapHint = snapped ? hint : QString();
  update();
}

void DrawingSheetView::setGrid(bool shown, double step) {
  if (!(step > 0.0)) {
    shown = false;
  }
  if (shown == m_gridShown && (!shown || step == m_gridStep)) {
    return;
  }
  m_gridShown = shown;
  if (step > 0.0) {
    m_gridStep = step;
  }
  qDebug().noquote() << (shown ? QStringLiteral("Drawing grid shown: %1 mm").arg(QString::number(step, 'g', 6))
                               : QStringLiteral("Drawing grid hidden"));
  update();
}

void DrawingSheetView::setViewDragSnap(bool snapped, const QPointF& delta) {
  if (m_drag != Drag::View && !(m_drag == Drag::Annotation && m_dragSelection)) {
    return;
  }
  if (snapped == m_viewDragSnapped && delta == m_viewDragSnap) {
    return;
  }
  m_viewDragSnapped = snapped;
  m_viewDragSnap = delta;
  update();
}

void DrawingSheetView::setLabelDragSnap(bool snapped, const QPointF& delta) {
  if (m_drag != Drag::Label && m_drag != Drag::Letter) {
    return;
  }
  if (snapped == m_viewDragSnapped && delta == m_viewDragSnap) {
    return;
  }
  m_viewDragSnapped = snapped;
  m_viewDragSnap = delta;
  update();
}

void DrawingSheetView::setGridSnap(std::function<std::optional<QPointF>(int view, const QPointF& at)> snap) {
  m_gridSnap = std::move(snap);
}

void DrawingSheetView::setSectionGrid(
    std::function<std::optional<QPointF>(const QPointF& at, const std::optional<QPointF>& slide)> grid) {
  m_sectionGrid = std::move(grid);
}

void DrawingSheetView::setPickRefused(std::function<bool(const ToolPicks& picks, const QPointF& next)> refused) {
  m_pickRefused = std::move(refused);
}

void DrawingSheetView::setParentRefused(std::function<bool(int view)> refused) {
  m_parentRefused = std::move(refused);
}

std::optional<QPointF> DrawingSheetView::viewLanding(bool freely) const {
  if (freely || !m_viewPreview || m_viewPreview->grid <= 0.0 ||
      m_viewPreview->motion == ViewPlacingPreview::Motion::Fixed || !placingViewPicks()) {
    return std::nullopt;
  }
  return m_viewPreview->placeFor(m_pointer, true);
}

void DrawingSheetView::logViewLanding(bool freely) {
  const std::optional<QPointF> place = viewLanding(freely);
  if (!place) {
    return;
  }
  // Where the click puts the view (mitcad#5970): its place on the grid,
  // its box there.
  const QRectF box = m_viewPreview->boxAt(*place);
  logPreview(QStringLiteral("view landing at %1,%2, box %3 x %4 about %5,%6")
                 .arg(place->x(), 0, 'f', 2)
                 .arg(place->y(), 0, 'f', 2)
                 .arg(box.width(), 0, 'f', 1)
                 .arg(box.height(), 0, 'f', 1)
                 .arg(box.center().x(), 0, 'f', 2)
                 .arg(box.center().y(), 0, 'f', 2));
}

void DrawingSheetView::setArrowSnap(std::function<std::optional<double>(int view, int end, double by)> snap) {
  m_arrowSnap = std::move(snap);
}

std::optional<double> DrawingSheetView::arrowSnap(bool freely) const {
  if (freely || !m_arrowSnap || m_drag != Drag::Arrow || !m_dragMoved) {
    return std::nullopt;
  }
  return m_arrowSnap(m_dragView, m_dragHandle, dragArrowMove());
}

std::optional<QPointF> DrawingSheetView::sectionGridClick(const QPointF& at) const {
  if (!m_sectionGrid || (m_picks.points.isEmpty() && viewAt(at) == 0)) {
    return std::nullopt; // its first click is on a view only
  }
  double angle = -1.0;
  const QPointF turned = lineEnd(at, std::nullopt, false, &angle);
  if (angle >= 0.0) {
    return m_sectionGrid(turned, turned - m_picks.points.last());
  }
  return m_sectionGrid(at, std::nullopt);
}

std::optional<QPointF> DrawingSheetView::gridClick(const QPointF& at, bool freely, bool* first) const {
  if (first != nullptr) {
    *first = false;
  }
  if (freely || m_placing) {
    return std::nullopt;
  }
  // A break's side on the grid before the model's points; a section's line
  // near none of them (mitcad#6124).
  if (m_pick == SheetPick::Line) {
    if (m_gridSnap) {
      if (const std::optional<QPointF> side = m_gridSnap(m_picks.points.isEmpty() ? viewAt(at) : m_picks.view, at)) {
        if (first != nullptr) {
          *first = true;
        }
        return side;
      }
    }
    return sectionGridClick(at);
  }
  if (!m_gridSnap) {
    return std::nullopt;
  }
  // Circle's and Rectangle's clicks too (mitcad#5357), as Line's.
  if (m_pick != SheetPick::Segment && m_pick != SheetPick::ArcPoints && m_pick != SheetPick::Circle &&
      m_pick != SheetPick::CirclePoints && m_pick != SheetPick::Corners) {
    return std::nullopt;
  }
  return m_gridSnap(m_picks.points.isEmpty() ? viewAt(at) : m_picks.view, at);
}

QPointF DrawingSheetView::landing() const {
  if (!m_gridPointer) {
    return m_pointer;
  }
  // A break's side on the grid first; a line's, an arc's or a section's
  // line's point at the model's point the pointer is near, else on the
  // grid.
  if (!m_gridFirst) {
    if (const std::optional<QPointF> point = hoverPoint()) {
      return *point;
    }
  }
  return *m_gridPointer;
}

std::optional<QPointF> DrawingSheetView::landingCross() const {
  // A section's line's corner or leg dragged (mitcad#6124): where the drag
  // leaves it, on the grid or, while the grid shows, on the parent's point.
  if (draggingCutLine()) {
    if (!m_dragMoved || !(m_cutGridded || (m_cutSnapped && m_gridShown))) {
      return std::nullopt;
    }
    if (m_drag == Drag::Depth) {
      const SheetView* v = view(m_dragView);
      if (v == nullptr || m_dragHandle < 0 || m_dragHandle >= v->depthLines.size()) {
        return std::nullopt;
      }
      const SheetView::DepthLine& depth = v->depthLines[m_dragHandle];
      return depth.line.center() + depth.behind * depthMove();
    }
    const QVector<QPointF> edited = editedCorners();
    const int k = m_dragHandle;
    if (k < 0 || k >= edited.size() || (m_drag == Drag::CutLeg && k + 1 >= edited.size())) {
      return std::nullopt;
    }
    return m_drag == Drag::CutLeg ? (edited[k] + edited[k + 1]) / 2.0 : edited[k];
  }
  if (!m_pointerIn || !m_gridPointer || m_placing) {
    return std::nullopt;
  }
  return landing();
}

void DrawingSheetView::setDraggedCallout(const QJsonObject& preview) {
  if (preview == m_draggedCallout) {
    return;
  }
  // The sheet picture omits the old callout while the live group is drawn
  // over it. Repaint the sheet only when this group starts or stops moving.
  if (preview.isEmpty() != m_draggedCallout.isEmpty()) {
    m_sheetPainted = false;
  }
  m_draggedCallout = preview;
  const QJsonObject group = preview.value(QStringLiteral("group")).toObject();
  for (const QJsonValue& value : group.value(QStringLiteral("items")).toArray()) {
    const QJsonArray fill = value.toObject().value(QStringLiteral("fill")).toArray();
    if (!fill.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing hole callout %1 drag arrow at %2")
                                .arg(m_dragView).arg(arrowPlace(pointOf(fill.first())));
      break;
    }
  }
  update();
}

bool DrawingSheetView::draggedTogether() const {
  // Several selected items dragged while the grid is shown (mitcad#4137).
  return (m_drag == Drag::View || m_drag == Drag::Annotation) && m_dragSelection && m_dragMoved && m_gridShown;
}

void DrawingSheetView::logBalloonPreview(bool snapped, const QPointF& delta) {
  const SheetAnnotation* dragged = annotation(m_dragView);
  if (dragged == nullptr || dragged->type != QStringLiteral("balloon") || m_draggedCallout.isEmpty()) {
    return;
  }
  QString number;
  QPointF at;
  QPointF tip;
  QString drawnNumber;
  QPointF drawnAt;
  QPointF drawnTip;
  if (!balloonParts(m_draggedCallout.value(QStringLiteral("group")).toObject(), &number, &at, &tip) ||
      !balloonParts(groupNamed(m_groups, QStringLiteral("A%1").arg(m_dragView)), &drawnNumber, &drawnAt, &drawnTip)) {
    return;
  }
  // Its number goes with the pointer, or with the drag's snap (the grid);
  // its leader stays on its anchor.
  const QPointF moved = at - drawnAt;
  const QString where = samePlace(moved, m_dragOffset)       ? QStringLiteral("at the pointer")
                        : snapped && samePlace(moved, delta) ? QStringLiteral("at its snap")
                                                             : QStringLiteral("off the pointer by %1 mm")
                                                                   .arg(distance(moved, m_dragOffset), 0, 'f', 2);
  const QString leader = samePlace(tip, drawnTip)
                             ? QStringLiteral("from its anchor")
                             : QStringLiteral("to %1, off its anchor %2").arg(sheetPlace(tip), sheetPlace(drawnTip));
  const QString line = QStringLiteral("Drawing balloon %1 drag preview: number %2 at %3 moved by %4 %5, leader %6")
                           .arg(m_dragView)
                           .arg(number, sheetPlace(at), sheetPlace(moved), where, leader);
  if (line != m_loggedBalloonPreview) {
    m_loggedBalloonPreview = line;
    qDebug().noquote() << line;
  }
}

bool DrawingSheetView::cancelDrag() {
  QString what;
  switch (m_drag) {
  case Drag::Annotation:
    what = QStringLiteral("annotation %1").arg(m_dragView);
    break;
  case Drag::View:
    what = QStringLiteral("view %1").arg(m_dragView);
    break;
  case Drag::Label:
    what = QStringLiteral("view %1 label").arg(m_dragView);
    break;
  case Drag::Letter:
    what = QStringLiteral("view %1 letter").arg(m_dragView);
    break;
  case Drag::DetailCircle:
    what = QStringLiteral("detail %1 circle").arg(m_dragView);
    break;
  case Drag::CutCorner:
  case Drag::CutLeg:
  case Drag::Depth:
  case Drag::Arrow:
    what = QStringLiteral("view %1 section line").arg(m_dragView);
    break;
  case Drag::Box:
    what = QStringLiteral("selection box");
    break;
  case Drag::Draft:
    // A drafting entity or a grip (mitcad#7453): it stays.
    what = QStringLiteral("drafting entity");
    break;
  case Drag::TableColumn:
    // A table's column's border (mitcad#4704): its width stays.
    what = QStringLiteral("table %1 column %2 border").arg(m_dragView).arg(m_tableColumn);
    break;
  case Drag::NoteEdge:
    // A note's text's edge (mitcad#8119): its width stays.
    what = QStringLiteral("note %1 edge").arg(m_dragView);
    break;
  case Drag::PageFrame:
    // The frame of a page of the Notebook (mitcad#8137): its size stays.
    what = QStringLiteral("page %1 frame").arg(m_dragView);
    break;
  case Drag::TableRow:
    // A custom table's row's border (mitcad#5430): its height stays.
    what = QStringLiteral("table %1 row %2 border").arg(m_dragView).arg(m_tableRow + 1);
    break;
  case Drag::SketchEnd:
    // A drawn line's or arc's end (mitcad#5003), a rectangle's corner
    // (mitcad#5357): it stays.
    what = (m_dragCorner ? QStringLiteral("rectangle %1 corner %2") : QStringLiteral("annotation %1 end %2"))
               .arg(m_dragView)
               .arg(m_dragHandle);
    break;
  default:
    return false;
  }
  if (m_dragSelection) {
    what = QStringLiteral("selection");
  }
  m_drag = Drag::None;
  m_dragCancelled = true;
  m_dragMoved = false;
  m_dragTip = false;
  m_dragSelection = false;
  m_shiftToggle = false;
  m_boxAdds = false;
  m_dragSnapped = false;
  m_viewDragSnapped = false;
  m_arrowSnapBy.reset();
  m_cutGridded = false;
  m_cutSnapped = false;
  m_dragOffset = QPointF();
  m_snapHint.clear();
  m_loggedBalloonPreview.clear();
  // The old one shows again where it was (the sheet picture left out a
  // dragged balloon's or a hole callout's group).
  setDraggedCallout({});
  qDebug().noquote() << QStringLiteral("Drawing drag canceled (Esc): %1").arg(what);
  emit dragCancelled();
  update();
  return true;
}

void DrawingSheetView::markEdit(const QString& what) {
  if (m_editClock.isValid() && !m_editSheetCame && m_editClock.elapsed() < kEditMarkKeptMs) {
    return;
  }
  m_editWhat = what;
  m_editSheetCame = false;
  m_editClock.start();
}

void DrawingSheetView::clearEdit() {
  m_editClock.invalidate();
  m_editSheetCame = false;
}

bool DrawingSheetView::draggedAlone() const {
  // A tip slid along its edge (mitcad#1295) does not snap.
  return m_drag == Drag::Annotation && !m_dragSelection && !m_dragTip && m_dragMoved;
}

void DrawingSheetView::askSnap(bool freely) {
  if (draggedAlone()) {
    emit annotationDragged(m_dragView, m_dragOffset, freely);
  } else if (m_drag == Drag::View && !m_dragSelection && m_dragMoved && m_gridShown) {
    // A view's place on the grid (mitcad#4137).
    emit viewDragged(m_dragView, m_dragOffset, freely);
  } else if ((m_drag == Drag::Label || m_drag == Drag::Letter) && m_dragMoved && m_gridShown) {
    // A label's or a letter's anchor on the grid (mitcad#4635).
    emit labelDragged(m_dragView, m_drag == Drag::Letter ? m_dragLetter : -1, m_dragOffset, freely);
  } else if (draggedTogether()) {
    // Several by the grid's snap of the one under the pointer.
    emit selectionDragged(m_drag == Drag::View ? m_dragView : 0, m_drag == Drag::Annotation ? m_dragView : 0,
                          m_dragOffset, freely);
  } else if (m_placing && m_pick == SheetPick::Picks && m_pointerIn) {
    emit placingMoved(m_pointer, freely);
  } else if (m_pointerIn && m_drag == Drag::None) {
    // A tool's click on the grid (mitcad#4635), or as clicked.
    bool first = false;
    const std::optional<QPointF> gridded = gridClick(m_pointer, freely, &first);
    m_gridFirst = first;
    if (gridded != m_gridPointer) {
      m_gridPointer = gridded;
      update();
    }
  }
  // A new view's place on the grid (mitcad#5970), or with Shift or Alt
  // where it is clicked; a viewing arrow's drag likewise.
  if (m_pointerIn && (m_drag == Drag::None || m_drag == Drag::OutOfView)) {
    logViewLanding(freely);
    update();
  } else if (m_drag == Drag::Arrow) {
    m_arrowSnapBy = arrowSnap(freely);
    update();
  } else if (draggingCutLine() && m_dragMoved) {
    // A section's line's corner or leg likewise (mitcad#6124).
    dragCutTo(m_pointer, freely);
    update();
  }
}

void DrawingSheetView::logPreview(const QString& what) {
  if (what == m_loggedPreview) {
    return;
  }
  m_loggedPreview = what;
  qDebug().noquote() << QStringLiteral("Drawing preview: %1").arg(what);
}

QRectF DrawingSheetView::previewBox() const {
  QSizeF extent;
  if (m_pick == SheetPick::Line && m_place && m_picks.points.size() > 1) {
    // A section: about its parent's size.
    if (const SheetView* cut = view(m_picks.view)) {
      extent = cut->box.size();
    }
  } else if (m_pick == SheetPick::Circle && m_picks.radius > 0.0) {
    // A detail: its circle at twice its parent's scale.
    extent = QSizeF(4.0 * m_picks.radius, 4.0 * m_picks.radius);
  } else if (m_pick == SheetPick::OutOfView) {
    const int source = m_drag == Drag::OutOfView ? m_dragView : m_parentView;
    if (const SheetView* from = view(source)) {
      extent = from->box.size();
    }
  } else if (m_pick == SheetPick::EdgeThenPlace && m_placing && m_auxEdge.length() > 0.0) {
    // An auxiliary view (mitcad#5184): about its parent's size, its middle
    // on the line square to the edge through the edge's middle, where the
    // pointer is along it.
    if (const SheetView* from = view(m_picks.view)) {
      extent = from->box.size();
    }
    const QPointF middle = m_auxEdge.center();
    const QPointF along = unitOf(m_auxEdge.p2() - m_auxEdge.p1());
    const QPointF across(-along.y(), along.x());
    const QPointF center = middle + across * dotOf(m_pointer - middle, across);
    if (!(extent.width() > 0.0) || !(extent.height() > 0.0)) {
      return {};
    }
    return QRectF(center.x() - extent.width() / 2.0, center.y() - extent.height() / 2.0, extent.width(),
                  extent.height());
  }
  if (!(extent.width() > 0.0) || !(extent.height() > 0.0)) {
    return {};
  }
  return QRectF(m_pointer.x() - extent.width() / 2.0, m_pointer.y() - extent.height() / 2.0, extent.width(),
                extent.height());
}

void DrawingSheetView::paintPreview(QPainter& painter) const {
  if (!m_pointerIn) {
    return;
  }
  painter.save();
  QPen pen(kSelected, 1.0, Qt::DashLine);
  pen.setCosmetic(true);
  painter.setPen(pen);
  painter.setBrush(Qt::NoBrush);
  // Where a dimension goes: the pointer, or the place it snaps to
  // (mitcad#1173).
  const bool snapped = m_snapped && m_placing && m_pick == SheetPick::Picks;
  const QPointF pointer = snapped ? m_snapAt : m_pointer;
  const QPointF now = toWidget(pointer);
  // A preview's value on the white paper, a little see-through.
  const QColor labelBacking(255, 255, 255, 200);
  if (m_placing && m_pick == SheetPick::Picks && !m_previewPoints.isEmpty()) {
    if (m_previewKind.startsWith(QStringLiteral("dimension")) && m_previewPoints.size() >= 2) {
      // As the model lays a linear dimension out: along the direction it
      // measures along (the model's, mitcad#1272; else the axis its picks
      // lie further apart along), its line through the placing click.
      const QPointF a = m_previewPoints[0];
      const QPointF b = m_previewPoints[1];
      QPointF d = m_previewDirection;
      if (d.isNull()) {
        d = std::abs(a.x() - b.x()) >= std::abs(a.y() - b.y()) ? QPointF(1.0, 0.0) : QPointF(0.0, 1.0);
      }
      // A point's foot on the line through the pointer along `d`.
      const auto foot = [&pointer, &d](const QPointF& p) {
        const QPointF v = p - pointer;
        return pointer + d * (v.x() * d.x() + v.y() * d.y());
      };
      const QPointF a2 = foot(a);
      const QPointF b2 = foot(b);
      painter.drawLine(toWidget(a), toWidget(a2));
      painter.drawLine(toWidget(b), toWidget(b2));
      QPen line(kSelected, 1.5);
      line.setCosmetic(true);
      painter.setPen(line);
      painter.drawLine(toWidget(a2), toWidget(b2));
      // Its value over the middle of its line (mitcad#1691), as the
      // model writes it; on the grid where the model puts it there
      // (mitcad#4276).
      if (!m_previewLabel.isEmpty()) {
        const QFontMetricsF metrics(painter.font());
        const QPointF middle = snapped && m_previewLabelAt ? toWidget(foot(*m_previewLabelAt))
                                                           : (toWidget(a2) + toWidget(b2)) / 2.0;
        const double w = metrics.horizontalAdvance(m_previewLabel) + 8.0;
        const double h = metrics.height() + 2.0;
        const QRectF box(middle.x() - w / 2.0, middle.y() - h - 3.0, w, h);
        painter.fillRect(box, labelBacking);
        painter.drawText(box, Qt::AlignCenter, m_previewLabel);
      }
    } else if (m_previewKind.startsWith(QStringLiteral("ordinate")) && m_previewPoints.size() >= 2 &&
               !m_previewDirection.isNull()) {
      // As the model lays an ordinate out (mitcad#3566): measured along
      // its Direction (the model's axis), its line from the point across
      // that axis to the pointer's level, its value at the line's end. The
      // pointer moving along the axis moves nothing.
      const QPointF p = m_previewPoints[1];
      const QPointF n(-m_previewDirection.y(), m_previewDirection.x());
      const QPointF v = pointer - p;
      const QPointF end = p + n * (v.x() * n.x() + v.y() * n.y());
      QPen line(kSelected, 1.5);
      line.setCosmetic(true);
      painter.setPen(line);
      painter.drawLine(toWidget(p), toWidget(end));
      if (!m_previewLabel.isEmpty()) {
        const QFontMetricsF metrics(painter.font());
        const QPointF tip = toWidget(end);
        const double w = metrics.horizontalAdvance(m_previewLabel) + 8.0;
        const double h = metrics.height() + 2.0;
        const QRectF box(tip.x() - w / 2.0, tip.y() - h / 2.0, w, h);
        painter.fillRect(box, labelBacking);
        painter.drawText(box, Qt::AlignCenter, m_previewLabel);
      }
    } else if (m_previewKind.startsWith(QStringLiteral("angle")) && m_previewPoints.size() == 3) {
      // An angle (mitcad#4500), as the model lays it out for a click here:
      // its arc about the corner through the pointer between the rays of
      // the sector the pointer is in (the model's), the rays dashed from
      // the corner to the arc, its value at the pointer.
      const QPointF c = m_previewPoints[0];
      const QPointF r1 = m_previewPoints[1] - c;
      const QPointF r2 = m_previewPoints[2] - c;
      const QPointF out = pointer - c;
      const double radius = std::hypot(out.x(), out.y());
      const double cross = r1.x() * r2.y() - r1.y() * r2.x();
      const double sweep = std::acos(std::clamp(r1.x() * r2.x() + r1.y() * r2.y(), -1.0, 1.0));
      const double start = cross >= 0.0 ? std::atan2(r1.y(), r1.x()) : std::atan2(r2.y(), r2.x());
      painter.drawLine(toWidget(c), toWidget(c + r1 * radius));
      painter.drawLine(toWidget(c), toWidget(c + r2 * radius));
      QPen line(kSelected, 1.5);
      line.setCosmetic(true);
      painter.setPen(line);
      QPolygonF arc;
      const int steps = std::max(8, static_cast<int>(std::ceil(sweep / 0.05)));
      for (int i = 0; i <= steps; ++i) {
        const double a = start + sweep * static_cast<double>(i) / static_cast<double>(steps);
        arc << toWidget(c + QPointF(std::cos(a), std::sin(a)) * radius);
      }
      painter.drawPolyline(arc);
      if (!m_previewLabel.isEmpty()) {
        const QFontMetricsF metrics(painter.font());
        const double w = metrics.horizontalAdvance(m_previewLabel) + 8.0;
        const double h = metrics.height() + 2.0;
        const QRectF box(now.x() - w / 2.0, now.y() - h - 3.0, w, h);
        painter.fillRect(box, labelBacking);
        painter.drawText(box, Qt::AlignCenter, m_previewLabel);
      }
    } else {
      // A leader from the pick to where its text or symbol goes, its
      // value in the box where the model says it (mitcad#1691).
      painter.drawLine(toWidget(m_previewPoints.last()), now);
      const QFontMetricsF metrics(painter.font());
      const double w =
          m_previewLabel.isEmpty() ? 36.0 : std::max(36.0, metrics.horizontalAdvance(m_previewLabel) + 10.0);
      const QRectF box(now.x() - w / 2.0, now.y() - 9.0, w, 18.0);
      painter.drawRect(box);
      if (!m_previewLabel.isEmpty()) {
        painter.drawText(box, Qt::AlignCenter, m_previewLabel);
      }
    }
    if (snapped) {
      paintSnapHint(painter, now, m_snapHint);
    }
  } else if (m_viewPreview && placingViewPicks()) {
    // The new view itself where a click puts it (mitcad#5931).
    paintViewPlacingPreview(painter);
  } else if ((m_placing && (m_pick == SheetPick::Line || m_pick == SheetPick::Circle ||
                             m_pick == SheetPick::EdgeThenPlace)) ||
             (m_pick == SheetPick::OutOfView && (m_drag == Drag::OutOfView ? m_dragMoved : viewAt(m_pointer) == 0))) {
    const QRectF box = previewBox();
    if (!box.isNull()) {
      painter.drawRect(QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized());
    }
  }
  painter.restore();
}

void DrawingSheetView::paintViewPlacingPreview(QPainter& painter) const {
  const ViewPlacingPreview& preview = *m_viewPreview;
  // Its place for a click at the pointer: on the grid unless Shift or Alt
  // is held, as the click's command snaps it.
  const QPointF place = preview.placeFor(m_pointer, !dragsFreely(QGuiApplication::keyboardModifiers()));
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  // A sheet point p of its lines (relative to its place) in the widget.
  const QTransform toDevice(m_zoom, 0.0, 0.0, -m_zoom, m_origin.x() + place.x() * m_zoom,
                            m_origin.y() - place.y() * m_zoom);
  QPen line(kSelected, 1.0);
  line.setCosmetic(true);
  painter.setPen(line);
  painter.setOpacity(0.8);
  for (const QVector<QPointF>& points : preview.lines) {
    painter.drawPolyline(toDevice.map(QPolygonF(points)));
  }
  painter.setOpacity(1.0);
  QPen dashed(kSelected, 1.0, Qt::DashLine);
  dashed.setCosmetic(true);
  painter.setPen(dashed);
  const QRectF box = preview.boxAt(place);
  painter.drawRect(QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized());
  // Where the click puts the view on the grid (mitcad#5970): a small cross
  // on its place, as a tool's click on the grid shows.
  if (viewLanding(dragsFreely(QGuiApplication::keyboardModifiers()))) {
    const QPointF mark = toWidget(place);
    const double arm = 5.0;
    QPen cross(kSelected, 1.5);
    cross.setCosmetic(true);
    painter.setPen(cross);
    painter.drawLine(mark - QPointF(arm, 0.0), mark + QPointF(arm, 0.0));
    painter.drawLine(mark - QPointF(0.0, arm), mark + QPointF(0.0, arm));
  }
  painter.restore();
}

void DrawingSheetView::setViewPlacingPreview(const std::optional<ViewPlacingPreview>& preview) {
  if (!preview && !m_viewPreview) {
    return;
  }
  m_viewPreview = preview;
  if (preview) {
    logPreview(QStringLiteral("view outline"));
    // Where a click at the pointer puts it on the grid (mitcad#5970).
    logViewLanding(dragsFreely(QGuiApplication::keyboardModifiers()));
  }
  update();
}

std::optional<ToolPicks> DrawingSheetView::placingViewPicks() const {
  if (!m_pointerIn) {
    return std::nullopt;
  }
  const QPointF at = m_pointer;
  // A section's line, a detail's circle or an auxiliary view's edge
  // drawn: the click places the view.
  if (m_placing &&
      (m_pick == SheetPick::Line || m_pick == SheetPick::Circle || m_pick == SheetPick::EdgeThenPlace)) {
    ToolPicks picks = m_picks;
    picks.points.append(at);
    return picks;
  }
  if (m_pick == SheetPick::Point && m_drag == Drag::None && m_picks.points.isEmpty()) {
    return ToolPicks{viewAt(at), {at}, 0.0, {}, {}, {}, {}};
  }
  if (m_pick == SheetPick::OutOfView) {
    // Dragged out of a view (as the release takes it), or clicked off the
    // views beside the parent.
    if (m_drag == Drag::OutOfView) {
      const SheetView* from = view(m_dragView);
      if (m_dragMoved && from != nullptr && !from->box.adjusted(-2.0, -2.0, 2.0, 2.0).contains(at)) {
        return ToolPicks{m_dragView, {at}, 0.0, {}, {}, {}, {}};
      }
      return std::nullopt;
    }
    if (m_drag == Drag::None && m_parentView != 0 && viewAt(at) == 0) {
      return ToolPicks{m_parentView, {at}, 0.0, {}, {}, {}, {}};
    }
  }
  return std::nullopt;
}

std::optional<QPointF> DrawingSheetView::viewMiddle(int id) const {
  const SheetView* v = view(id);
  if (v == nullptr || v->box.isNull()) {
    return std::nullopt;
  }
  return v->box.center();
}

void DrawingSheetView::setHint(const QString& text) {
  if (text == m_hint) {
    return;
  }
  m_hint = text;
  if (!text.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing hint: %1").arg(logname::text(text));
  }
  update();
}

void DrawingSheetView::setPick(SheetPick pick, bool place) {
  m_pick = pick;
  m_place = place && (pick == SheetPick::Line || pick == SheetPick::Circle || pick == SheetPick::Picks ||
                      pick == SheetPick::ViewThenPlace || pick == SheetPick::EdgeThenPlace);
  disarmHold(); // another tool: a press held now opens no list (mitcad#3190)
  resetPicks();
  m_lineCorners = 2; // a section's straight line or a break's sides
  m_lineSquared = false;
  if (pick != SheetPick::OutOfView) {
    m_parentView = 0;
  }
  setCursor(pick == SheetPick::None ? Qt::ArrowCursor : Qt::CrossCursor);
  m_overTableBorder = false;
  m_overTableRow = false;
  m_overPageFrame = Qt::ArrowCursor;
  placeStaleMarkers();
  update();
}

void DrawingSheetView::setLineCorners(int corners, bool squared) {
  m_lineCorners = corners;
  m_lineSquared = squared;
  resetPicks();
  update();
}

bool DrawingSheetView::draggingCutLine() const {
  return m_drag == Drag::CutCorner || m_drag == Drag::CutLeg || m_drag == Drag::Depth;
}

bool DrawingSheetView::draggingSketchEnd() const { return m_drag == Drag::SketchEnd; }

QList<int> DrawingSheetView::draggedSketchItems() const {
  if (m_drag != Drag::SketchEnd) {
    return {};
  }
  if (m_dragCorner) {
    return rectangleSides(m_dragView);
  }
  return {m_dragView};
}

void DrawingSheetView::setSegmentAngles(bool on) {
  m_segmentAngles = on;
  update();
}

void DrawingSheetView::setEdgeDirection(std::optional<double> degrees) {
  if (degrees == m_edgeDirection || (!degrees && !placesSegmentEnd() && m_drag != Drag::SketchEnd)) {
    return;
  }
  m_edgeDirection = degrees;
  if (degrees) {
    qDebug().noquote() << QStringLiteral("Drawing line direction from an edge: %1 degrees").arg(*degrees, 0, 'f', 1);
  }
  update();
}

void DrawingSheetView::setEdgeDirectionAt(std::function<void(int view, const QPointF& at)> ask) {
  m_edgeDirectionAt = std::move(ask);
}

QVector<QPointF> DrawingSheetView::sketchPoints(const SheetAnnotation& a) {
  if (a.lines.isEmpty()) {
    return {};
  }
  const QPointF start = a.lines.first().p1();
  const QPointF end = a.lines.last().p2();
  if (a.type == QStringLiteral("line")) {
    return {start, end};
  }
  // An arc (a circle has no ends; mitcad#4685).
  constexpr double kTurn = 6.283185307179586;
  if (a.type == QStringLiteral("arc") && a.arcRadius > 0.0 && a.arcTurn < kTurn - 1e-6) {
    return {a.arcCenter, start, end};
  }
  return {};
}

QVector<QPointF> DrawingSheetView::sketchGrips(const SheetAnnotation& a) {
  if (const QVector<QPointF> points = sketchPoints(a); !points.isEmpty()) {
    return points;
  }
  // A circle (mitcad#5357): its centre moves it, a quadrant sets its
  // radius.
  constexpr double kTurn = 6.283185307179586;
  if (a.type == QStringLiteral("arc") && !a.lines.isEmpty() && a.arcRadius > 0.0 && a.arcTurn >= kTurn - 1e-6) {
    const QPointF c = a.arcCenter;
    const double r = a.arcRadius;
    return {c, c + QPointF(r, 0.0), c + QPointF(0.0, r), c - QPointF(r, 0.0), c - QPointF(0.0, r)};
  }
  return {};
}

QList<int> DrawingSheetView::rectangleSides(int id) const {
  const SheetAnnotation* a = annotation(id);
  if (a == nullptr || a->type != QStringLiteral("line") || !a->json.value(QStringLiteral("rectangle")).isDouble()) {
    return {};
  }
  const QJsonValue tie = a->json.value(QStringLiteral("rectangle"));
  QVector<const SheetAnnotation*> sides;
  for (const SheetAnnotation& side : m_annotations) {
    if (side.type == QStringLiteral("line") && side.view == a->view && !side.lines.isEmpty() &&
        side.json.value(QStringLiteral("rectangle")) == tie) {
      sides << &side;
    }
  }
  if (sides.size() != 4) {
    return {};
  }
  std::sort(sides.begin(), sides.end(),
            [](const SheetAnnotation* l, const SheetAnnotation* r) { return l->id < r->id; });
  // Joined: each side starts where the one before ends.
  for (qsizetype k = 0; k < 4; ++k) {
    if (distance(sides[k]->lines.last().p2(), sides[(k + 1) % 4]->lines.first().p1()) > 1e-3) {
      return {};
    }
  }
  QList<int> ids;
  for (const SheetAnnotation* side : std::as_const(sides)) {
    ids << side->id;
  }
  return ids;
}

QList<int> DrawingSheetView::hoveredAnnotations() const {
  if (m_hoveredAnnotation == 0) {
    return {};
  }
  const QList<int> sides = rectangleSides(m_hoveredAnnotation);
  return sides.isEmpty() ? QList<int>{m_hoveredAnnotation} : sides;
}

QList<int> DrawingSheetView::selectedRectangle() const {
  if (m_selected != 0 || !m_moreViews.isEmpty() || m_moreAnnotations.size() != 3) {
    return {};
  }
  const QList<int> sides = rectangleSides(m_selectedAnnotation);
  for (const int side : sides) {
    if (!isSelectedAnnotation(side)) {
      return {};
    }
  }
  return sides;
}

QVector<QPointF> DrawingSheetView::rectangleCornerMoved(const QVector<QPointF>& corners, int corner, QPointF to) {
  if (corners.size() != 4) {
    return corners;
  }
  // Its first corner `a` and its third `b`; the second lies at (b.x, a.y),
  // the fourth at (a.x, b.y).
  QPointF a = corners[0];
  QPointF b = corners[2];
  switch (corner) {
  case 0:
    a = to;
    break;
  case 1:
    a.setY(to.y());
    b.setX(to.x());
    break;
  case 2:
    b = to;
    break;
  case 3:
    a.setX(to.x());
    b.setY(to.y());
    break;
  default:
    break;
  }
  return {a, QPointF(b.x(), a.y()), b, QPointF(a.x(), b.y())};
}

QVector<QPointF> DrawingSheetView::cornersOf(const QList<int>& sides) const {
  QVector<QPointF> corners;
  for (const int id : sides) {
    const SheetAnnotation* side = annotation(id);
    if (side == nullptr || side->lines.isEmpty()) {
      return {};
    }
    corners << side->lines.first().p1();
  }
  return corners;
}

int DrawingSheetView::rectangleCornerAt(const QPointF& sheet) const {
  if (m_pick != SheetPick::None) {
    return -1;
  }
  const QVector<QPointF> corners = cornersOf(selectedRectangle());
  const double reach = std::max(0.8, kHandlePixels / m_zoom);
  for (qsizetype k = 0; k < corners.size(); ++k) {
    if (distance(corners[k], sheet) <= reach) {
      return static_cast<int>(k);
    }
  }
  return -1;
}

int DrawingSheetView::sketchEndAt(const QPointF& sheet) const {
  if (m_pick != SheetPick::None || selectionSize() != 1 || m_selectedAnnotation == 0) {
    return -1;
  }
  const SheetAnnotation* a = annotation(m_selectedAnnotation);
  if (a == nullptr) {
    return -1;
  }
  const QVector<QPointF> points = sketchGrips(*a);
  const double reach = std::max(0.8, kHandlePixels / m_zoom);
  // A line's two ends, an arc's start and end (not its centre); a
  // circle's centre and quadrants (mitcad#5357).
  for (int i = points.size() == 3 ? 1 : 0; i < points.size(); ++i) {
    if (distance(points[i], sheet) <= reach) {
      return i;
    }
  }
  return -1;
}

QPointF DrawingSheetView::sketchEndTarget(const QPointF& at, bool freely, double* angle) const {
  if (angle != nullptr) {
    *angle = -1.0;
  }
  const SheetAnnotation* a = annotation(m_dragView);
  if (freely || a == nullptr) {
    return at;
  }
  // A point of its view first, as Line's clicks snap; on the sheet, and in
  // a view too, a point of what else is drawn on the sheet (mitcad#5553),
  // not of the item dragged (draggedSketchItems).
  if (m_pointSnap) {
    if (const std::optional<QPointF> snapped = m_pointSnap(a->view, at)) {
      return *snapped;
    }
  }
  // On the grid of its view, or the sheet's (mitcad#4635).
  if (m_gridSnap) {
    if (const std::optional<QPointF> gridded = m_gridSnap(a->view, at)) {
      return *gridded;
    }
  }
  // A line's end turned from its other end, as Line's second click (not a
  // rectangle's corner, mitcad#5357: its sides stay along the sheet).
  const QVector<QPointF> points = sketchPoints(*a);
  if (!m_dragCorner && points.size() == 2 && m_dragHandle >= 0 && m_dragHandle < 2) {
    if (const std::optional<LineAngleSnap> turned =
            snapLineAngleAlong(points[1 - m_dragHandle], at, m_edgeDirection)) {
      if (angle != nullptr) {
        *angle = turned->angle;
      }
      return turned->to;
    }
  }
  return at;
}

DrawingSheetView::Drag DrawingSheetView::cutHandleAt(const QPointF& sheet, int* index) const {
  const SheetView* v = selectionSize() == 1 ? view(m_selected) : nullptr;
  // A section's line, or an auxiliary view's viewing arrow (mitcad#5184).
  if (v == nullptr || (v->cutCorners.size() < 2 && v->arrowCount == 0)) {
    return Drag::None;
  }
  const double reach = std::max(1.0, kHandlePixels / m_zoom);
  for (int end = 0; end < v->arrowCount; ++end) {
    if (distance(v->arrowEnds[end], sheet) <= reach) {
      *index = end;
      return Drag::Arrow;
    }
  }
  const int n = static_cast<int>(v->cutCorners.size());
  const bool offset = v->cutKind == QStringLiteral("offset");
  for (int k = 0; k < n; ++k) {
    // An offset section's ends only: its other corners move with its legs.
    if (offset && k != 0 && k != n - 1) {
      continue;
    }
    if (distance(v->cutCorners[k], sheet) <= reach) {
      *index = k;
      return Drag::CutCorner;
    }
  }
  if (offset) {
    for (int k = 0; k + 1 < n; ++k) {
      if (distance((v->cutCorners[k] + v->cutCorners[k + 1]) / 2.0, sheet) <= reach) {
        *index = k;
        return Drag::CutLeg;
      }
    }
  }
  // Its depth's lines, each by its middle (mitcad#6983).
  for (int k = 0; k < static_cast<int>(v->depthLines.size()); ++k) {
    if (distance(v->depthLines[k].line.center(), sheet) <= reach) {
      *index = k;
      return Drag::Depth;
    }
  }
  return Drag::None;
}

double DrawingSheetView::depthMove() const {
  const SheetView* v = view(m_dragView);
  if (v == nullptr || m_dragHandle < 0 || m_dragHandle >= v->depthLines.size()) {
    return 0.0;
  }
  const SheetView::DepthLine& depth = v->depthLines[m_dragHandle];
  return dotOf(m_dragTo - depth.line.center(), depth.behind);
}

QVector<QPointF> DrawingSheetView::editedCorners() const {
  const SheetView* v = view(m_dragView);
  if (v == nullptr) {
    return {};
  }
  QVector<QPointF> corners = v->cutCorners;
  const int n = static_cast<int>(corners.size());
  const int k = m_dragHandle;
  if (k < 0 || k >= n || n < 2) {
    return corners;
  }
  const bool offset = v->cutKind == QStringLiteral("offset");
  if (m_drag == Drag::CutCorner && offset) {
    // An offset section's end slides along its leg, the leg staying
    // square to its jog.
    const QPointF along = unitOf(corners[k] - (k == 0 ? corners[1] : corners[n - 2]));
    corners[k] += along * dotOf(m_dragTo - corners[k], along);
  } else if (m_drag == Drag::CutCorner) {
    corners[k] = m_dragTo;
  } else if (m_drag == Drag::CutLeg && k + 1 < n) {
    // A leg moved across itself, the jogs beside it following.
    const QPointF along = unitOf(corners[k + 1] - corners[k]);
    const QPointF across(-along.y(), along.x());
    const QPointF shift = across * dotOf(m_dragTo - (corners[k] + corners[k + 1]) / 2.0, across);
    corners[k] += shift;
    corners[k + 1] += shift;
  }
  return corners;
}

void DrawingSheetView::dragCutTo(const QPointF& at, bool freely) {
  m_dragTo = at;
  m_cutGridded = false;
  m_cutSnapped = false;
  m_cutAngle = -1.0;
  const SheetView* cut = view(m_dragView);
  if (cut == nullptr || cut->parent == 0) {
    return;
  }
  // An end turns along the straight edge the pointer passes over or square
  // to it (mitcad#6983): an offset section's end slides along its leg, and
  // an angled section's bend has a leg on each side.
  const bool turns = m_drag == Drag::CutCorner && cut->cutKind != QStringLiteral("offset") &&
                     (m_dragHandle == 0 || m_dragHandle == static_cast<int>(cut->cutCorners.size()) - 1);
  if (turns && m_edgeDirectionAt) {
    m_edgeDirectionAt(cut->parent, at);
  }
  if (freely) {
    return;
  }
  // The parent's points first, as Section View's clicks.
  if (m_pointSnap) {
    if (const std::optional<QPointF> snapped = m_pointSnap(cut->parent, at)) {
      m_dragTo = *snapped;
      m_cutSnapped = true;
      return;
    }
  }
  if (m_drag == Drag::Depth) {
    // Its middle, across the line (mitcad#6983).
    if (m_sectionGrid && m_dragHandle >= 0 && m_dragHandle < cut->depthLines.size()) {
      const SheetView::DepthLine& depth = cut->depthLines[m_dragHandle];
      if (const std::optional<QPointF> to =
              m_sectionGrid(depth.line.center() + depth.behind * depthMove(), depth.behind)) {
        m_dragTo = *to;
        m_cutGridded = true;
      }
    }
    return;
  }
  const QVector<QPointF>& corners = cut->cutCorners;
  const int n = static_cast<int>(corners.size());
  const int k = m_dragHandle;
  if (k < 0 || k >= n || n < 2) {
    return;
  }
  // An end from its neighbour, turned as Section View's second click.
  std::optional<LineAngleSnap> turned;
  if (turns) {
    const QPointF from = k == 0 ? corners[1] : corners[n - 2];
    turned = snapLineAngleAlong(from, at, m_edgeDirection);
    // Off the grid onto the edge's directions only: an end near none of
    // them stays where it is dropped.
    if (turned && m_edgeDirection && std::abs(std::remainder(turned->angle - *m_edgeDirection, 90.0)) < 1e-6) {
      m_dragTo = turned->to;
      m_cutAngle = turned->angle;
    }
  }
  if (!m_sectionGrid) {
    return;
  }
  std::optional<QPointF> to;
  if (m_drag == Drag::CutLeg) {
    // Its middle, across the leg.
    if (k + 1 < n) {
      const QPointF along = unitOf(corners[k + 1] - corners[k]);
      const QPointF across(-along.y(), along.x());
      const QPointF middle = (corners[k] + corners[k + 1]) / 2.0;
      to = m_sectionGrid(middle + across * dotOf(at - middle, across), across);
    }
  } else if (cut->cutKind == QStringLiteral("offset")) {
    const QPointF along = unitOf(corners[k] - (k == 0 ? corners[1] : corners[n - 2]));
    to = m_sectionGrid(corners[k] + along * dotOf(at - corners[k], along), along);
  } else {
    // A turned end along its direction; an angled section's bend is not
    // turned.
    to = turned ? m_sectionGrid(turned->to, turned->to - (k == 0 ? corners[1] : corners[n - 2]))
                : m_sectionGrid(at, std::nullopt);
  }
  if (to) {
    m_dragTo = *to;
    m_cutGridded = true;
    if (turned) {
      m_cutAngle = turned->angle;
    }
  }
}

double DrawingSheetView::arrowMove() const {
  if (m_drag == Drag::Arrow && m_arrowSnapBy) {
    return *m_arrowSnapBy;
  }
  return dragArrowMove();
}

double DrawingSheetView::dragArrowMove() const {
  const SheetView* v = view(m_dragView);
  if (v == nullptr || m_dragHandle < 0 || m_dragHandle > 1) {
    return 0.0;
  }
  return dotOf(m_dragOffset, v->arrowOutward[m_dragHandle]);
}

void DrawingSheetView::setParentView(int id) {
  m_parentView = view(id) != nullptr ? id : 0;
  update();
}

void DrawingSheetView::selectView(int id) {
  const int chosen = view(id) != nullptr ? id : 0;
  const bool several = !m_moreViews.isEmpty() || !m_moreAnnotations.isEmpty();
  m_moreViews.clear();
  m_moreAnnotations.clear();
  if (chosen == m_selected && !several) {
    return;
  }
  m_selected = chosen;
  if (chosen != 0) {
    // One selection: the annotation's goes.
    m_selectedAnnotation = 0;
    qDebug().noquote() << QStringLiteral("Drawing view %1 selected").arg(chosen);
  }
  emit viewSelected(chosen);
  update();
}

const SheetView* DrawingSheetView::view(int id) const {
  for (const SheetView& v : m_views) {
    if (v.id == id && id != 0) {
      return &v;
    }
  }
  return nullptr;
}

bool DrawingSheetView::detailCircle(int id, QPointF* center, double* radius) const {
  const SheetView* v = view(id);
  if (v == nullptr || v->type != QStringLiteral("detail")) {
    return false;
  }
  const QJsonObject circle = v->json.value(QStringLiteral("circle")).toObject();
  // On its parent's sheet, where it is drawn (mitcad#6961).
  if (circle.isEmpty() || (!v->callout && v->json.value(QStringLiteral("parent_sheet")).isDouble())) {
    return false;
  }
  *center = pointOf(circle.value(QStringLiteral("center")));
  *radius = circle.value(QStringLiteral("radius")).toDouble();
  return *radius > 0.0;
}

int DrawingSheetView::viewAt(const QPointF& sheet) const {
  int best = 0;
  double area = 0.0;
  for (const SheetView& v : m_views) {
    // A little room around thin views: 2 mm, and at least 4 pixels on a
    // sheet shown small (a narrow window beside a wide panel), where 2 mm
    // is less than a pixel and a view a few mm thick could not be clicked.
    const double room = std::max(2.0, 4.0 / std::max(m_zoom, 1e-6));
    const QRectF box = v.box.adjusted(-room, -room, room, room);
    if (v.box.width() > 0.0 || v.box.height() > 0.0) {
      if (box.contains(sheet)) {
        const double a = box.width() * box.height();
        if (best == 0 || a < area) {
          best = v.id;
          area = a;
        }
      }
    }
  }
  return best;
}

int DrawingSheetView::pickViewAt(const QPointF& sheet) const {
  const int under = viewAt(sheet);
  if (under != 0) {
    return under;
  }
  // Near its lines as annotationAt reaches, whatever else is drawn there
  // (a dimension's extension line often runs along an Edge Extension's).
  const double reach = std::max(0.8, 4.0 / m_zoom);
  int best = 0;
  double nearest = 0.0;
  for (const SheetAnnotation& a : m_annotations) {
    // An arc or a circle drawn in the view too (mitcad#6705): a pitch
    // circle may run round the part.
    if (a.view == 0 || (a.type != QStringLiteral("edge_extension") && a.type != QStringLiteral("line") &&
                        a.type != QStringLiteral("arc"))) {
      continue;
    }
    for (const QLineF& line : a.lines) {
      const double d = segmentDistance(sheet, line);
      if (d <= reach && (best == 0 || d < nearest)) {
        best = a.view;
        nearest = d;
      }
    }
  }
  return best;
}

void DrawingSheetView::fit() {
  const double margin = 24.0;
  // Beside what covers it, and above the room the command line's strip
  // takes when a command first asks (mitcad#5381), unless that leaves too
  // little.
  QRect room = rect().marginsRemoved(m_fitMargins + QMargins(0, 0, 0, m_roomBelow));
  if (room.width() < width() / 2 || room.height() < height() / 2) {
    room = rect();
  }
  const double w = std::max(1.0, room.width() - 2.0 * margin);
  const double h = std::max(1.0, room.height() - 2.0 * margin);
  m_zoom = std::max(0.05, std::min(w / m_width, h / m_height));
  m_origin = QPointF(room.left() + (room.width() - m_width * m_zoom) / 2.0,
                     room.top() + (room.height() + m_height * m_zoom) / 2.0);
  m_fitted = true;
  m_everFitted = true;
  logPlaces();
  sheetMoved();
}

void DrawingSheetView::setFitMargins(const QMargins& margins) {
  if (margins == m_fitMargins) {
    return;
  }
  m_fitMargins = margins;
  if (m_fitted) {
    fit();
    update();
  }
}

void DrawingSheetView::setRoomBelow(int pixels) {
  pixels = std::max(0, pixels);
  if (pixels == m_roomBelow) {
    return;
  }
  m_roomBelow = pixels;
  // The strip taking that room now: the held place is the fitted one.
  if (m_fitted && !m_holdPlace) {
    fit();
    update();
  }
}

QPointF DrawingSheetView::toSheet(const QPointF& widget) const {
  return {(widget.x() - m_origin.x()) / m_zoom, (m_origin.y() - widget.y()) / m_zoom};
}

QPointF DrawingSheetView::toWidget(const QPointF& sheet) const {
  return {m_origin.x() + sheet.x() * m_zoom, m_origin.y() - sheet.y() * m_zoom};
}

void DrawingSheetView::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  const auto inWindow = [this](const QPointF& sheet) {
    const QPoint at = mapTo(window(), toWidget(sheet).toPoint());
    return QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
  };
  QStringList lines;
  lines << QStringLiteral("Drawing sheet view %1 %2 %3")
               .arg(inWindow({0.0, 0.0}), inWindow({100.0, 0.0}), inWindow({0.0, 100.0}));
  // The same unrounded, for the test driver's drawing-sheet-click: on a
  // sheet shown small the rounded points above are off by a few mm.
  {
    const QPointF origin = mapTo(window(), m_origin);
    lines << QStringLiteral("Drawing sheet origin %1,%2 zoom %3")
                 .arg(origin.x(), 0, 'f', 3)
                 .arg(origin.y(), 0, 'f', 3)
                 .arg(m_zoom, 0, 'f', 6);
  }
  for (const SheetView& v : std::as_const(m_views)) {
    if (v.box.width() > 0.0 || v.box.height() > 0.0) {
      lines << QStringLiteral("Drawing view %1 at %2").arg(v.id).arg(inWindow(v.box.center()));
    }
    // Its label, which a drag moves (mitcad#1909).
    if (!v.labelBox.isEmpty()) {
      lines << QStringLiteral("Drawing view %1 label at %2").arg(v.id).arg(inWindow(v.labelBox.center()));
    }
    // A section's letters on its parent's line, each of which a drag moves
    // (mitcad#3466).
    for (int end = 0; end < 2; ++end) {
      if (!v.letterBoxes[end].isEmpty()) {
        lines << QStringLiteral("Drawing view %1 letter %2 at %3")
                     .arg(v.id)
                     .arg(end)
                     .arg(inWindow(v.letterBoxes[end].center()));
      }
    }
    // A section's line's corners and arrows, which a drag moves once it is
    // selected (mitcad#3954).
    for (int k = 0; k < static_cast<int>(v.cutCorners.size()); ++k) {
      lines << QStringLiteral("Drawing view %1 cut corner %2 at %3").arg(v.id).arg(k).arg(inWindow(v.cutCorners[k]));
    }
    for (int end = 0; end < v.arrowCount; ++end) {
      lines << QStringLiteral("Drawing view %1 arrow %2 at %3").arg(v.id).arg(end).arg(inWindow(v.arrowEnds[end]));
    }
    // And the lines where its depth ends (mitcad#6983).
    for (int k = 0; k < static_cast<int>(v.depthLines.size()); ++k) {
      lines << QStringLiteral("Drawing view %1 depth line %2 at %3")
                   .arg(v.id)
                   .arg(k)
                   .arg(inWindow(v.depthLines[k].line.center()));
    }
    QPointF center;
    double radius = 0.0;
    if (detailCircle(v.id, &center, &radius)) {
      lines << QStringLiteral("Drawing detail %1 circle at %2").arg(v.id).arg(inWindow(center));
    }
  }
  // The out-of-date views' markers (mitcad#3649): where they are, what
  // they count and whether they found a clear place.
  {
    QVector<QRect> taken;
    for (const SheetView& v : std::as_const(m_views)) {
      const QToolButton* marker = m_staleMarkers.value(v.id, nullptr);
      if (marker == nullptr) {
        continue;
      }
      bool clear = false;
      const QRect place = staleMarkerPlace(v, marker->sizeHint(), taken, &clear);
      taken.append(place);
      const QPoint at = mapTo(window(), place.center());
      lines << QStringLiteral("Drawing view %1 out-of-date marker at %2,%3: %4 not shown, %5 gone (%6)")
                   .arg(v.id)
                   .arg(at.x())
                   .arg(at.y())
                   .arg(staleMissing(v.json))
                   .arg(staleGone(v.json))
                   .arg(clear ? QStringLiteral("clear") : QStringLiteral("overlaps"));
    }
  }
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (!a.box.isNull()) {
      // A point that picks it: on its text or a line, not its box's middle.
      lines << QStringLiteral("Drawing annotation %1 at %2").arg(a.id).arg(inWindow(a.handle));
    }
    // Its triangle or arrow, which a drag slides along its edge
    // (mitcad#1295).
    if (!a.tip.isEmpty()) {
      // A datum's triangle or dot (mitcad#1296); a frame's arrow is a
      // triangle too; a surface finish symbol's root a square about it
      // (mitcad#4170).
      const QString kind = a.tip.size() == 3   ? QStringLiteral("triangle")
                           : a.tip.size() == 4 ? QStringLiteral("root")
                                               : QStringLiteral("dot");
      lines << QStringLiteral("Drawing annotation %1 tip at %2 (%3)").arg(a.id).arg(inWindow(tipCenter(a.tip)), kind);
    }
  }
  for (const SheetAnnotation& a : std::as_const(m_modelItems)) {
    lines << QStringLiteral("Drawing model item %1 at %2")
                 .arg(a.json.value(QStringLiteral("name")).toString(), inWindow(a.handle));
  }
  // The selected table column's right border, the middle of its height,
  // which a drag moves while the table is selected alone (mitcad#4758).
  {
    TableBorder border;
    if (tableBorder(&border)) {
      lines << QStringLiteral("Drawing table %1 column %2 border at %3")
                   .arg(m_tableColumnAnnotation)
                   .arg(m_tableColumn, inWindow({border.right, (border.top + border.bottom) / 2.0}));
    }
    // The same border in each further block of a split table (mitcad#5596),
    // from block 2: a drag there sets the column's width in every block.
    const QList<TableBorder> borders = tableBorders();
    for (qsizetype k = 1; k < borders.size(); ++k) {
      const TableBorder& more = borders.at(k);
      lines << QStringLiteral("Drawing table %1 column %2 border in block %3 at %4")
                   .arg(m_tableColumnAnnotation)
                   .arg(m_tableColumn)
                   .arg(k + 1)
                   .arg(inWindow({more.right, (more.top + more.bottom) / 2.0}));
    }
    // The outer edge of the text of the note selected alone (mitcad#8119).
    if (bool right = true; noteBox(&border, &right)) {
      lines << QStringLiteral("Drawing note %1 edge at %2")
                   .arg(m_selectedAnnotation)
                   .arg(inWindow({right ? border.right : border.left, (border.top + border.bottom) / 2.0}));
    }
    // What resizes the frame of the page of the Notebook selected alone
    // (mitcad#8137): its right edge, its lower edge and their corner.
    if (const QRectF frame = pageFrame(); !frame.isNull()) {
      lines << QStringLiteral("Drawing page %1 frame right at %2 lower at %3 corner at %4")
                   .arg(QString::number(m_selectedAnnotation), inWindow({frame.right(), frame.center().y()}),
                        inWindow({frame.center().x(), frame.top()}), inWindow({frame.right(), frame.top()}));
    }
    // A custom table's selected row's lower border, the middle of its
    // width (mitcad#5430).
    if (tableRowBorder(&border)) {
      lines << QStringLiteral("Drawing table %1 row %2 border at %3")
                   .arg(m_tableRowAnnotation)
                   .arg(m_tableRow + 1)
                   .arg(inWindow({(border.left + border.right) / 2.0, border.bottom}));
    }
  }
  // Each custom table's cells by their middles (mitcad#5430), rows and
  // columns from 1, which a click chooses and a double-click types in.
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (a.type != QStringLiteral("custom_table") || a.broken) {
      continue;
    }
    const QJsonObject grid = a.json.value(QStringLiteral("grid")).toObject();
    const QJsonArray x = grid.value(QStringLiteral("x")).toArray();
    const QJsonArray y = grid.value(QStringLiteral("y")).toArray();
    for (qsizetype row = 0; row + 1 < y.size(); ++row) {
      for (qsizetype column = 0; column + 1 < x.size(); ++column) {
        const QPointF middle((x.at(column).toDouble() + x.at(column + 1).toDouble()) / 2.0,
                             (y.at(row).toDouble() + y.at(row + 1).toDouble()) / 2.0);
        lines << QStringLiteral("Drawing table %1 cell %2,%3 at %4")
                     .arg(a.id)
                     .arg(row + 1)
                     .arg(column + 1)
                     .arg(inWindow(middle));
      }
    }
  }
  // An inspection table's cells that take a text and its items' rows, by
  // their middles (mitcad#6963).
  for (const SheetAnnotation& a : std::as_const(m_annotations)) {
    if (a.type != QStringLiteral("inspection_table")) {
      continue;
    }
    for (const QJsonValue& value : a.json.value(QStringLiteral("typed_cells")).toArray()) {
      const QJsonObject cell = value.toObject();
      lines << QStringLiteral("Drawing inspection table %1 item %2 %3 at %4")
                   .arg(QString::number(a.id), QString::number(cell.value(QStringLiteral("item")).toInt()),
                        cell.value(QStringLiteral("column")).toString(),
                        inWindow(boxOf(cell.value(QStringLiteral("box"))).center()));
    }
    for (const QJsonValue& value : a.json.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = value.toObject();
      lines << QStringLiteral("Drawing inspection table %1 row of item %2 at %3")
                   .arg(QString::number(a.id), QString::number(item.value(QStringLiteral("item")).toInt()),
                        inWindow(boxOf(item.value(QStringLiteral("box"))).center()));
    }
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void DrawingSheetView::startPlacing() {
  m_placing = true;
  qDebug().noquote() << QStringLiteral("Drawing placing view");
  emit placing();
  update();
}

void DrawingSheetView::resetPicks() {
  m_picks = ToolPicks();
  m_auxEdge = QLineF();
  m_edgeDirection.reset();
  m_pickMarks = QJsonArray();
  m_placing = false;
  m_hoverMarks = QJsonArray();
  m_previewKind.clear();
  m_previewPoints.clear();
  m_previewDirection = QPointF();
  m_previewLabel.clear();
  m_previewLabelAt.reset();
  m_hoverWords.clear();
  m_picksWhilePlacing = false;
  m_loggedPreview.clear();
  m_snapped = false;
  m_snapHint.clear();
  m_gridPointer.reset();
  // A new view's preview is of the picks (mitcad#5931).
  m_viewPreview.reset();
  if (m_drag == Drag::OutOfView) {
    m_drag = Drag::None;
  }
}

void DrawingSheetView::paintSheet(qreal ratio, const QString& why) {
  // The widget and a margin round it (mitcad#3390), so that a pan shows
  // what comes into sight from the picture too; its corners on whole
  // device pixels, so that the picture shown unmoved is what painting the
  // sheet into the widget gives.
  const double mx = width() * kPictureMargin;
  const double my = height() * kPictureMargin;
  const int left = static_cast<int>(std::floor(-mx * ratio));
  const int top = static_cast<int>(std::floor(-my * ratio));
  const int right = static_cast<int>(std::ceil((width() + mx) * ratio));
  const int bottom = static_cast<int>(std::ceil((height() + my) * ratio));
  m_sheetPicture = QPixmap(QSize(std::max(1, right - left), std::max(1, bottom - top)));
  m_sheetPicture.setDevicePixelRatio(ratio);
  // What the sheet lies on: the theme's, or the color chosen in
  // Preferences (mitcad#5227).
  m_sheetPicture.fill(surroundingsColor());
  m_pictureAt = QPointF(left / ratio, top / ratio);
  m_pictureZoom = m_zoom;
  m_pictureOrigin = m_origin;
  m_pictureSize = size();
  QPainter painter(&m_sheetPicture);
  painter.translate(-m_pictureAt);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setFont(font());
  // The paper with a shadow.
  const QRectF paper(toWidget({0.0, m_height}), toWidget({m_width, 0.0}));
  painter.fillRect(paper.translated(3.0, 3.0), QColor(0, 0, 0, 40));
  // The paper: white, or the color chosen in Preferences (mitcad#5227).
  painter.fillRect(paper, m_paper);
  const QJsonObject dragged = m_draggedCallout.value(QStringLiteral("group")).toObject();
  // The shaded views' layers for this picture, painted on workers when
  // they are not yet (mitcad#4558).
  ShadeFrame frame;
  frame.zoom = m_zoom;
  frame.origin = m_origin;
  frame.at = m_pictureAt;
  frame.pixels = m_sheetPicture.size();
  frame.ratio = ratio;
  prepareShadeLayers(frame);
  paintItems(painter, m_groups, dragged.value(QStringLiteral("id")).toString(), &frame);
  // 2D drafting over the items (mitcad#4737).
  if (m_draftingOverlay) {
    painter.save();
    m_draftingOverlay(painter, QTransform(m_zoom, 0.0, 0.0, -m_zoom, m_origin.x(), m_origin.y()), m_zoom);
    painter.restore();
  }
  m_sheetPainted = true;
  ++m_sheetPaints;
  // For UI tests (mitcad#3390): the shaded views are walked again only
  // here, not for every frame of a pan or a zoom.
  qDebug().noquote() << QStringLiteral("Drawing sheet painted (%1): %2 shaded areas, %3 pan or zoom steps since "
                                       "its last paint")
                            .arg(why)
                            .arg(m_shadedAreas)
                            .arg(m_motionSteps);
  m_motionSteps = 0;
  m_paintWhy = QStringLiteral("changed");
  // An edit's time to the screen (mitcad#4659): each paint after its
  // sheet came, until its shaded layers are painted too.
  if (m_editClock.isValid() && m_editSheetCame) {
    const int painting = shadeLayersPending();
    qDebug().noquote() << QStringLiteral("Drawing %1 shown in %2 ms (%3, %4 shaded layers painting)")
                              .arg(m_editWhat)
                              .arg(m_editClock.elapsed())
                              .arg(why)
                              .arg(painting);
    if (painting == 0) {
      clearEdit();
    }
  }
}

void DrawingSheetView::paintEvent(QPaintEvent* /*event*/) {
  // The sheet from its picture, painted again only when it changed
  // (mitcad#759: a shaded view's triangles and every text are not walked
  // again for a move of the pointer); a pan or a zoom shows the picture
  // moved and scaled until the zoom's resolution or what comes into sight
  // needs it painted again, or the motion ends (mitcad#3390); what is
  // selected, hovered and placed over it.
  const qreal ratio = devicePixelRatioF();
  QString why = m_paintWhy;
  if (m_sheetPainted && (m_pictureSize != size() || m_sheetPicture.devicePixelRatio() != ratio)) {
    m_sheetPainted = false;
    why = QStringLiteral("another size");
  }
  if (m_sheetPainted && pictureMoved()) {
    const double k = m_zoom / m_pictureZoom;
    if (!(k <= kPictureRescale && k >= 1.0 / kPictureRescale)) {
      m_sheetPainted = false;
      why = QStringLiteral("zoom resolution");
    } else if (!pictureCovers()) {
      m_sheetPainted = false;
      why = QStringLiteral("more in sight");
    }
  }
  if (!m_sheetPainted) {
    paintSheet(ratio, why);
  }
  markPrivateAreas();
  QPainter painter(this);
  if (pictureMoved()) {
    // Where the sheet is now: the picture's points go where their sheet
    // points are, scaled smoothly.
    const double k = m_zoom / m_pictureZoom;
    painter.fillRect(rect(), surroundingsColor());
    painter.save();
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.translate(m_origin);
    painter.scale(k, k);
    painter.translate(-m_pictureOrigin);
    painter.drawPixmap(m_pictureAt, m_sheetPicture);
    painter.restore();
  } else {
    painter.drawPixmap(m_pictureAt, m_sheetPicture);
  }
  // Snap to Grid (mitcad#4137): the sheet's grid points, over the picture
  // and never into it (nor into a print or a file), where they are apart
  // enough to see, as the title block editor draws its own.
  if (m_gridShown && m_gridStep * m_zoom >= 6.0) {
    const QRectF paper(toWidget(QPointF(0.0, m_height)), toWidget(QPointF(m_width, 0.0)));
    const QRectF shown = paper.normalized().intersected(QRectF(rect()));
    if (!shown.isEmpty()) {
      const QPointF low = toSheet(shown.bottomLeft());
      const QPointF high = toSheet(shown.topRight());
      const double step = m_gridStep;
      const auto first = [step](double from) { return std::ceil(std::max(0.0, from) / step - 1e-9) * step; };
      painter.save();
      // Dark on the white paper, as the title block editor's; the paper's
      // ink, faint, on a paper chosen in Preferences (mitcad#5227).
      QColor dot = draftInk(m_paper);
      dot.setAlpha(kGridPoint.alpha());
      QPen dots(dot, 1.0);
      dots.setCosmetic(true);
      painter.setPen(dots);
      QVector<QPointF> points;
      for (double x = first(std::min(low.x(), high.x())); x <= std::min(std::max(low.x(), high.x()), m_width) + 1e-9;
           x += step) {
        for (double y = first(std::min(low.y(), high.y()));
             y <= std::min(std::max(low.y(), high.y()), m_height) + 1e-9; y += step) {
          points.append(toWidget(QPointF(x, y)));
        }
      }
      painter.drawPoints(points.constData(), static_cast<int>(points.size()));
      painter.restore();
    }
  }
  painter.setRenderHint(QPainter::Antialiasing);
  if (!m_draggedCallout.isEmpty()) {
    painter.save();
    paintItems(painter, QJsonArray{m_draggedCallout.value(QStringLiteral("group"))});
    painter.restore();
  }

  // The views: the selected one, the one under the pointer, a tool's
  // parent.
  const auto outline = [&](const SheetView& v, const QColor& colour, Qt::PenStyle style, const QPointF& offset) {
    if (v.box.width() <= 0.0 && v.box.height() <= 0.0) {
      return;
    }
    const QRectF box = v.box.adjusted(-2.0, -2.0, 2.0, 2.0).translated(offset);
    QPen pen(colour, 1.5, style);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized());
  };
  // Views the model could not draw: a red box at their place, with why.
  for (const SheetView& v : std::as_const(m_views)) {
    if (v.error.isEmpty() || (v.box.width() <= 0.0 && v.box.height() <= 0.0)) {
      continue;
    }
    const QRectF box(toWidget(v.box.bottomLeft()), toWidget(v.box.topRight()));
    QPen pen(kBroken, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(QColor(kBroken.red(), kBroken.green(), kBroken.blue(), 24));
    painter.drawRect(box.normalized());
    painter.drawText(box.normalized().adjusted(4.0, 4.0, -4.0, -4.0), Qt::AlignCenter | Qt::TextWordWrap,
                     viewProblemText(v.json, v.id, v.error));
  }
  // Views whose new scale the model works out (mitcad#1997): a dashed box
  // where their old lines are shown scaled, and what is happening.
  for (auto it = m_updating.cbegin(); it != m_updating.cend(); ++it) {
    const SheetView* v = view(it.key());
    if (v == nullptr || (v->box.width() <= 0.0 && v->box.height() <= 0.0)) {
      continue;
    }
    const QPointF at = pointOf(v->json.value(QStringLiteral("place")));
    const double k = it.value();
    const QRectF scaled =
        QRectF(at + (v->box.topLeft() - at) * k, at + (v->box.bottomRight() - at) * k).normalized();
    const QRectF box =
        QRectF(toWidget(scaled.bottomLeft()), toWidget(scaled.topRight())).normalized().adjusted(-4.0, -4.0, 4.0, 4.0);
    QPen pen(kHovered, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(box);
    painter.drawText(box.adjusted(4.0, 4.0, -4.0, -4.0), Qt::AlignHCenter | Qt::AlignTop, tr("Updating…"));
  }
  for (const SheetView& v : std::as_const(m_views)) {
    if (isSelectedView(v.id)) {
      outline(v, kSelected, Qt::SolidLine, {});
    } else if (v.id == m_parentView) {
      outline(v, kSelected, Qt::DashLine, {});
    } else if (v.id == m_hovered) {
      outline(v, kHovered, Qt::SolidLine, {});
    }
  }
  // A view being dragged: where it goes; several selected go together.
  if ((m_drag == Drag::View || m_drag == Drag::Annotation) && m_dragMoved) {
    for (const SheetView& v : std::as_const(m_views)) {
      if ((m_drag == Drag::View && v.id == m_dragView) || (m_dragSelection && isSelectedView(v.id))) {
        // Where its place, or the one under the pointer of several, snaps
        // to the grid (mitcad#4137).
        outline(v, kSelected, Qt::DashLine, m_viewDragSnapped ? m_viewDragSnap : m_dragOffset);
      }
    }
  }
  // A table's column's border being dragged (mitcad#4704): where it goes.
  if (m_drag == Drag::TableColumn && m_dragMoved) {
    const double x = std::max(m_dragBorder.left, m_dragBorder.right + m_dragOffset.x());
    QPen pen(kSelected, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawLine(toWidget({x, m_dragBorder.top}), toWidget({x, m_dragBorder.bottom}));
  }
  // A note's text's outer edge being dragged (mitcad#8119): its box as wide
  // as it goes; its lines follow when it is dropped.
  if (m_drag == Drag::NoteEdge && m_dragMoved) {
    const double left = m_dragRight ? m_dragBorder.left : std::min(m_dragBorder.right, m_dragBorder.left + m_dragOffset.x());
    const double right =
        m_dragRight ? std::max(m_dragBorder.left, m_dragBorder.right + m_dragOffset.x()) : m_dragBorder.right;
    QPen pen(kSelected, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(QRectF(toWidget({left, m_dragBorder.top}), toWidget({right, m_dragBorder.bottom})).normalized());
  }
  // The frame of a page of the Notebook being dragged (mitcad#8137): where
  // it goes; its text follows when it is dropped.
  if (m_drag == Drag::PageFrame && m_dragMoved) {
    const QRectF frame = draggedFrame();
    QPen pen(kSelected, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(QRectF(toWidget(frame.bottomLeft()), toWidget(frame.topRight())).normalized());
  }
  // A custom table's row's lower border being dragged (mitcad#5430).
  if (m_drag == Drag::TableRow && m_dragMoved) {
    const double y = std::min(m_dragBorder.top, m_dragBorder.bottom + m_dragOffset.y());
    QPen pen(kSelected, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    painter.drawLine(toWidget({m_dragBorder.left, y}), toWidget({m_dragBorder.right, y}));
  }
  // A view's label being dragged (mitcad#1909): where it goes.
  if (m_drag == Drag::Label && m_dragMoved) {
    const SheetView* dragged = view(m_dragView);
    if (dragged != nullptr && !dragged->labelBox.isEmpty()) {
      // Its anchor on the sheet's grid (mitcad#4635).
      const QRectF box = dragged->labelBox.translated(m_viewDragSnapped ? m_viewDragSnap : m_dragOffset);
      QPen pen(kSelected, 1.5, Qt::DashLine);
      pen.setCosmetic(true);
      painter.setPen(pen);
      painter.setBrush(Qt::NoBrush);
      painter.drawRect(QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized());
    }
  }
  // A section's letter being dragged (mitcad#3466): where it goes, the
  // other letter and the arrows staying.
  if (m_drag == Drag::Letter && m_dragMoved) {
    const SheetView* dragged = view(m_dragView);
    if (dragged != nullptr && !dragged->letterBoxes[m_dragLetter].isEmpty()) {
      const QRectF box =
          dragged->letterBoxes[m_dragLetter].translated(m_viewDragSnapped ? m_viewDragSnap : m_dragOffset);
      QPen pen(kSelected, 1.5, Qt::DashLine);
      pen.setCosmetic(true);
      painter.setPen(pen);
      painter.setBrush(Qt::NoBrush);
      painter.drawRect(QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized());
    }
  }
  // Every corner the views show while Always show corners is on
  // (mitcad#1338): on the screen only, under what is hovered and picked.
  if (!m_cornerDots.isEmpty()) {
    painter.save();
    painter.setPen(Qt::NoPen);
    QColor dot = kHovered;
    dot.setAlpha(210);
    painter.setBrush(dot);
    for (const QPointF& p : std::as_const(m_cornerDots)) {
      painter.drawEllipse(toWidget(p), m_cornerDotRadius, m_cornerDotRadius);
    }
    painter.restore();
  }
  paintAnnotations(painter);
  // The 2D drafting snap (mitcad#4738).
  if (m_draftHooks.paint) {
    m_draftHooks.paint(painter, [this](const QPointF& p) { return toWidget(p); });
  }
  // The title block editor's block (mitcad#1625).
  if (m_blockEditor != nullptr) {
    paintBlockEditor(painter);
  }
  // A selected detail's circle on its parent, which a drag moves.
  QPointF circleCenter;
  double circleRadius = 0.0;
  if (detailCircle(m_selected, &circleCenter, &circleRadius)) {
    const QPointF offset = m_drag == Drag::DetailCircle ? m_dragOffset : QPointF();
    QPen ring(kSelected, 1.5, m_drag == Drag::DetailCircle ? Qt::DashLine : Qt::SolidLine);
    ring.setCosmetic(true);
    painter.setPen(ring);
    painter.setBrush(Qt::NoBrush);
    const double r = circleRadius * m_zoom;
    painter.drawEllipse(toWidget(circleCenter + offset), r, r);
  }
  // A selected section's line on its parent (mitcad#3954): a square on each
  // corner of its cut a drag moves (an offset section's ends, and the
  // middles of its legs), a ring on each arrow's end; while one is
  // dragged, the line where it goes.
  if (const SheetView* cut = selectionSize() == 1 ? view(m_selected) : nullptr;
      cut != nullptr && (cut->cutCorners.size() >= 2 || cut->arrowCount > 0) && m_pick == SheetPick::None) {
    painter.save();
    QPen handle(kSelected, 1.5);
    handle.setCosmetic(true);
    painter.setPen(handle);
    painter.setBrush(Qt::white);
    const int n = static_cast<int>(cut->cutCorners.size());
    const bool offset = cut->cutKind == QStringLiteral("offset");
    const double h = kHandlePixels - 2.0;
    for (int k = 0; k < n; ++k) {
      if (!offset || k == 0 || k == n - 1) {
        painter.drawRect(QRectF(toWidget(cut->cutCorners[k]) - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
      }
      if (offset && k + 1 < n) {
        const QPointF middle = toWidget((cut->cutCorners[k] + cut->cutCorners[k + 1]) / 2.0);
        painter.drawRect(QRectF(middle - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
      }
    }
    for (int end = 0; end < cut->arrowCount; ++end) {
      painter.drawEllipse(toWidget(cut->arrowEnds[end]), h / 2.0, h / 2.0);
    }
    // Where its depth ends (mitcad#6983): a dashed line behind each leg with
    // a square in its middle; while one is dragged, all of them where they
    // go.
    if (!cut->depthLines.isEmpty()) {
      const double by = m_dragMoved && m_drag == Drag::Depth ? depthMove() : 0.0;
      QPen dashed(kSelected, 1.5, Qt::DashLine);
      dashed.setCosmetic(true);
      for (const SheetView::DepthLine& depth : cut->depthLines) {
        const QLineF line = depth.line.translated(depth.behind * by);
        painter.setPen(dashed);
        painter.drawLine(toWidget(line.p1()), toWidget(line.p2()));
        painter.setPen(handle);
        painter.drawRect(QRectF(toWidget(line.center()) - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
      }
    }
    if (m_dragMoved && (m_drag == Drag::CutCorner || m_drag == Drag::CutLeg)) {
      QPen dashed(kSelected, 1.5, Qt::DashLine);
      dashed.setCosmetic(true);
      painter.setPen(dashed);
      painter.setBrush(Qt::NoBrush);
      QPolygonF edited;
      for (const QPointF& p : editedCorners()) {
        edited << toWidget(p);
      }
      painter.drawPolyline(edited);
      // The angle an end was turned onto, beside it (mitcad#6983).
      if (m_drag == Drag::CutCorner && m_cutAngle >= 0.0) {
        paintSnapHint(painter, toWidget(m_dragTo), tr("%1°").arg(QString::number(m_cutAngle, 'g', 4)));
      }
    } else if (m_dragMoved && m_drag == Drag::Arrow && m_dragHandle >= 0 && m_dragHandle < 2) {
      QPen dashed(kSelected, 1.5, Qt::DashLine);
      dashed.setCosmetic(true);
      painter.setPen(dashed);
      painter.setBrush(Qt::NoBrush);
      const QPointF from = cut->arrowEnds[m_dragHandle];
      const QPointF to = from + cut->arrowOutward[m_dragHandle] * arrowMove();
      painter.drawLine(toWidget(from), toWidget(to));
      painter.drawEllipse(toWidget(to), h, h);
    }
    painter.restore();
  }
  // The rubber band of a tool: a line, a circle, a projected view's place.
  QPen band(kSelected, 1.5, Qt::DashLine);
  band.setCosmetic(true);
  painter.setPen(band);
  painter.setBrush(Qt::NoBrush);
  if (m_placing && !m_picks.points.isEmpty()) {
    // The line or circle drawn, and a line from it to where the view goes.
    const QPointF first = toWidget(m_picks.points.first());
    QPointF from = first;
    if (m_pick == SheetPick::Line && m_picks.points.size() > 1) {
      // Its corners in turn (mitcad#3954: a line of more than one leg).
      QPolygonF corners;
      for (const QPointF& p : m_picks.points) {
        corners << toWidget(p);
      }
      painter.drawPolyline(corners);
      from = (first + corners.last()) / 2.0;
    } else if (m_pick == SheetPick::Circle) {
      const double r = m_picks.radius * m_zoom;
      painter.drawEllipse(first, r, r);
    } else if (m_pick == SheetPick::EdgeThenPlace && m_auxEdge.length() > 0.0) {
      // The edge an auxiliary view is taken square to (mitcad#5184).
      painter.drawLine(toWidget(m_auxEdge.p1()), toWidget(m_auxEdge.p2()));
      from = toWidget(m_auxEdge.center());
    }
    if (m_pointerIn) {
      QPen thin(kSelected, 1.0, Qt::DotLine);
      thin.setCosmetic(true);
      painter.setPen(thin);
      painter.drawLine(from, toWidget(m_pointer));
    }
  } else if (m_pointerIn && !m_picks.points.isEmpty()) {
    const QPointF first = toWidget(m_picks.points.first());
    const QPointF now = toWidget(m_pointer);
    if (m_pick == SheetPick::Line) {
      // To where the click would go (mitcad#1362): the point it snaps to,
      // or turned onto a multiple of 45 degrees with its angle beside it.
      // A break's side on the grid first (mitcad#4635); a section's line
      // near no point on the grid, along its angle when it is turned
      // (mitcad#6124).
      double angle = -1.0;
      const std::optional<QPointF> snap = m_gridPointer && m_gridFirst ? m_gridPointer : hoverPoint();
      QPointF target = lineEnd(m_pointer, snap, dragsFreely(QGuiApplication::keyboardModifiers()), &angle);
      if (!snap && m_gridPointer) {
        target = *m_gridPointer;
      }
      const QPointF end = toWidget(target);
      // The corners so far of a line of more than one leg (mitcad#3954),
      // and a ring on the last one where a click ends the line.
      QPolygonF corners;
      for (const QPointF& p : m_picks.points) {
        corners << toWidget(p);
      }
      corners << end;
      painter.drawPolyline(corners);
      if (m_lineCorners <= 0 && m_picks.points.size() >= 3 &&
          distance(toWidget(m_picks.points.last()), now) <= kPolygonClose) {
        painter.drawEllipse(toWidget(m_picks.points.last()), kPolygonClose, kPolygonClose);
      }
      if (angle >= 0.0) {
        paintSnapHint(painter, end, tr("%1°").arg(QString::number(angle, 'g', 4)));
      }
    } else if (m_pick == SheetPick::Segment) {
      // To where the click lands (mitcad#4635: on the grid), turned onto
      // an angle with the angle beside it near no point it snaps to
      // (mitcad#5003).
      double angle = -1.0;
      QPointF end = landing();
      if (!hoverPoint() && !m_gridPointer) {
        const QPointF turned = lineEnd(m_pointer, std::nullopt, dragsFreely(QGuiApplication::keyboardModifiers()), &angle);
        if (angle >= 0.0) {
          end = turned;
        }
      }
      painter.drawLine(first, toWidget(end));
      if (angle >= 0.0) {
        paintSnapHint(painter, toWidget(end), tr("%1°").arg(QString::number(angle, 'g', 4)));
      }
    } else if (m_pick == SheetPick::Circle || m_pick == SheetPick::CirclePoints) {
      // A detail's circle through where its edge's click lands
      // (mitcad#4635: on the grid), or a drawn circle about its centre
      // (mitcad#4685) with its radius to where its click lands (on the
      // grid, mitcad#5357).
      const double r = distance(first, toWidget(landing()));
      painter.drawEllipse(first, r, r);
      if (m_pick == SheetPick::CirclePoints) {
        painter.drawLine(first, toWidget(landing()));
      }
    } else if (m_pick == SheetPick::Corners) {
      // A rectangle from its first corner to where the click lands
      // (mitcad#4685; on the grid, mitcad#5357).
      painter.drawRect(QRectF(first, toWidget(landing())).normalized());
    } else if (m_pick == SheetPick::ArcPoints) {
      // The arc's centre, then its circle through the start (mitcad#729).
      const QPointF target = landing();
      painter.drawLine(first, toWidget(target));
      if (m_picks.points.size() > 1) {
        const double r = distance(first, toWidget(m_picks.points[1]));
        painter.drawEllipse(first, r, r);
        // While the clicks land on the grid (mitcad#4635), the arc its end
        // click there makes: from its start counter-clockwise to the
        // circle's point in the direction of the target (arc_through), a
        // dot on its end, which is the target only when that lies on the
        // circle.
        const QPointF center = m_picks.points.first();
        const QPointF start = m_picks.points[1];
        const double radius = distance(center, start);
        if (m_gridPointer && radius > 0.0 && distance(center, target) > 0.0) {
          const double from = std::atan2(start.y() - center.y(), start.x() - center.x());
          double to = std::atan2(target.y() - center.y(), target.x() - center.x());
          while (to <= from + 1e-12) {
            to += 2.0 * kPi;
          }
          QPen arc(kSelected, 2.0);
          arc.setCosmetic(true);
          painter.save();
          painter.setPen(arc);
          painter.drawArc(QRectF(first.x() - r, first.y() - r, 2.0 * r, 2.0 * r),
                          static_cast<int>(std::lround(from * 180.0 / kPi * 16.0)),
                          static_cast<int>(std::lround((to - from) * 180.0 / kPi * 16.0)));
          const QPointF end = center + QPointF(std::cos(to), std::sin(to)) * radius;
          painter.setBrush(kSelected);
          painter.drawEllipse(toWidget(end), 3.0, 3.0);
          painter.restore();
        }
      }
    } else if (m_pick == SheetPick::Polygon) {
      // A local section's boundary so far (mitcad#3519), on to the
      // pointer; a ring on the first corner where a click closes it.
      QPolygonF corners;
      for (const QPointF& p : m_picks.points) {
        corners << toWidget(p);
      }
      painter.drawPolyline(corners);
      painter.drawLine(corners.last(), now);
      if (corners.size() >= 3 && distance(first, now) <= kPolygonClose) {
        painter.drawEllipse(first, kPolygonClose, kPolygonClose);
      }
    }
  }
  // Where a tool's click lands on the grid (mitcad#4635): a small cross on
  // the point, also before its first click; where a section's line's corner
  // or leg dragged lands likewise (mitcad#6124).
  if (const std::optional<QPointF> lands = landingCross()) {
    const QPointF mark = toWidget(*lands);
    const double arm = 5.0;
    painter.save();
    QPen cross(kSelected, 1.5);
    cross.setCosmetic(true);
    painter.setPen(cross);
    painter.drawLine(mark - QPointF(arm, 0.0), mark + QPointF(arm, 0.0));
    painter.drawLine(mark - QPointF(0.0, arm), mark + QPointF(0.0, arm));
    painter.restore();
  }
  if (m_drag == Drag::OutOfView && m_dragMoved) {
    if (const SheetView* v = view(m_dragView)) {
      painter.drawLine(toWidget(v->box.center()), toWidget(m_pointer));
    }
  }
  // A box selection's window (mitcad#3651): a solid line from left to
  // right (what lies inside), dashed from right to left (also what it
  // crosses), over a faint fill of the selection's color; the 3D view's
  // window shares the look (view/WindowBoxLook.hpp, mitcad#5419).
  if (m_drag == Drag::Box && m_dragMoved) {
    painter.save();
    const WindowBoxLook look = windowBoxLook(kSelected, windowBoxCrossing(0.0, m_dragOffset.x()));
    QPen pen(look.line, kWindowBoxLineWidth, look.penStyle());
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(look.fill);
    painter.drawRect(QRectF(toWidget(m_dragFrom), toWidget(m_dragFrom + m_dragOffset)).normalized());
    painter.restore();
  }
  // What is placed, under the pointer (mitcad#725).
  paintPreview(painter);
  // The tool's hint over the top of the sheet, as the 3D view shows one.
  if (!m_hint.isEmpty()) {
    const QFontMetrics metrics(font());
    const int w = metrics.horizontalAdvance(m_hint) + 24;
    const int h = metrics.height() + 10;
    const QRectF pill((width() - w) / 2.0, 8.0, w, h);
    drawPill(painter, pill, m_hint);
  }
  // The model draws the sheet in a job (mitcad#1997): said under the hint.
  if (!m_busyNote.isEmpty()) {
    const QFontMetrics metrics(font());
    const int w = metrics.horizontalAdvance(m_busyNote) + 24;
    const int h = metrics.height() + 10;
    const double top = m_hint.isEmpty() ? 8.0 : 8.0 + h + 6.0;
    const QRectF pill((width() - w) / 2.0, top, w, h);
    drawPill(painter, pill, m_busyNote);
  }
  // What a click would pick under the pointer, in words (mitcad#1691), at
  // the foot of the sheet: the status of the pointer, never kept in the
  // message history.
  if (!m_hoverWords.isEmpty()) {
    const QFontMetrics metrics(font());
    const int w = metrics.horizontalAdvance(m_hoverWords) + 24;
    const int h = metrics.height() + 10;
    const QRectF pill((width() - w) / 2.0, height() - h - 8.0, w, h);
    drawPill(painter, pill, m_hoverWords);
  }
}

void DrawingSheetView::paintAnnotations(QPainter& painter) const {
  const auto widgetBox = [this](const QRectF& box) {
    return QRectF(toWidget(box.bottomLeft()), toWidget(box.topRight())).normalized();
  };
  painter.save();
  // Annotations whose picks are gone: a warning's box beside their view, with
  // their id and why.
  for (const SheetAnnotation& a : m_annotations) {
    if (!a.broken || a.box.isNull()) {
      continue;
    }
    QPen pen(kBroken, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(QColor(kBroken.red(), kBroken.green(), kBroken.blue(), 24));
    const QRectF box = widgetBox(a.box);
    painter.drawRect(box);
    painter.drawText(box.adjusted(2.0, 0.0, -2.0, 0.0), Qt::AlignCenter, QStringLiteral("%1 ⚠").arg(a.id));
  }
  // A page of the Notebook whose text does not fit its frame, or that shows
  // what is not there (mitcad#8137): a warning's frame with the sign and why
  // under it. On the screen only: print and exports draw the sheet alone.
  for (const SheetAnnotation& a : m_annotations) {
    if (!isNotebookPage(a) || a.box.isNull() || a.json.value(QStringLiteral("warning")).toString().isEmpty()) {
      continue;
    }
    QPen pen(kBroken, 1.5, Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    const QRectF box = widgetBox(a.box);
    painter.drawRect(box);
    const QString words = QStringLiteral("⚠ ") + (a.json.value(QStringLiteral("overflows")).toBool()
                                                      ? tr("The page does not fit its frame")
                                                      : tr("Something this page shows is missing"));
    const QFontMetricsF metrics(painter.font());
    painter.drawText(QRectF(box.left(), box.bottom() + 2.0, metrics.horizontalAdvance(words) + 4.0, metrics.height()),
                     Qt::AlignLeft | Qt::AlignVCenter, words);
  }
  // The selected one, the one under the pointer (a drawn rectangle's four
  // sides together, mitcad#5496), the one dragged.
  const QList<int> hoveredNotes = hoveredAnnotations();
  for (const SheetAnnotation& a : m_annotations) {
    const bool selected = isSelectedAnnotation(a.id);
    if (a.box.isNull() || (!selected && !hoveredNotes.contains(a.id))) {
      continue;
    }
    // Dragged, alone or with the others selected.
    const bool dragged = m_dragMoved && ((m_drag == Drag::Annotation && a.id == m_dragView) ||
                                         ((m_drag == Drag::Annotation || m_drag == Drag::View) &&
                                          m_dragSelection && selected));
    QPen pen(selected ? kSelected : kHovered, 1.5, dragged ? Qt::DashLine : Qt::SolidLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    // A dimension dragged alone by its snapped drag (mitcad#1173).
    const bool snappedDrag = dragged && m_dragSnapped && draggedAlone();
    // A note's or a balloon's arrowhead dragged alone (mitcad#3186): its
    // text or circle stays, the arrowhead's outline goes with the pointer.
    const bool arrowAlone = dragged && a.id == m_dragView && m_dragTip && keepsLabelOnTipDrag(a.type);
    // Several dragged together by the grid's snap (mitcad#4137).
    const QPointF together = m_dragSelection && m_viewDragSnapped ? m_viewDragSnap : m_dragOffset;
    const QPointF offset = dragged && !arrowAlone ? (snappedDrag ? m_dragSnap : together) : QPointF();
    if (arrowAlone) {
      QPolygonF moved;
      for (const QPointF& p : a.tip) {
        moved << toWidget(p + m_dragOffset);
      }
      painter.drawPolygon(moved);
    }
    QRectF box = a.box.translated(offset);
    if (dragged && a.id == m_dragView) {
      const QJsonArray previewBox = m_draggedCallout.value(QStringLiteral("box")).toArray();
      if (previewBox.size() == 2) {
        box = QRectF(pointOf(previewBox.at(0)), pointOf(previewBox.at(1))).normalized();
      }
    }
    const QRectF drawn = widgetBox(box.adjusted(-kOutlineRoom, -kOutlineRoom, kOutlineRoom, kOutlineRoom));
    // A dimension dragged alone is drawn where it goes, the model's
    // preview of it (mitcad#3466): its whole box only with Show Dimension
    // Drag Box, or until the first preview comes; its spacing hint stays.
    // A balloon dragged alone is drawn so too, its circle, number and
    // leader in place of its outline (mitcad#4620).
    const bool previewOnly =
        dragged && a.id == m_dragView && draggedAlone() && !m_draggedCallout.isEmpty() &&
        ((isDimensionType(a.type) && !m_dragBox) || a.type == QStringLiteral("balloon"));
    // A drawn line or arc (mitcad#5003): marked along its own path, not by
    // its box, and selected alone a handle on each of its ends (an arc's
    // start and end) in the handles' color (docs/ui-conventions.md,
    // Handles in the view); while one is dragged, where it goes.
    // A circle's grips (mitcad#5357): its centre and its four quadrants.
    const QVector<QPointF> ends = sketchGrips(a);
    const bool sketched = (a.type == QStringLiteral("line") || a.type == QStringLiteral("arc")) && !a.lines.isEmpty();
    if (sketched) {
      QColor tint = selected ? kSelected : kHovered;
      tint.setAlpha(kMarkAlpha);
      QPen along(tint, kPickMarkWidth + kMarkMargin, dragged ? Qt::DashLine : Qt::SolidLine, Qt::RoundCap,
                 Qt::RoundJoin);
      along.setCosmetic(true);
      painter.setPen(along);
      for (const QLineF& line : a.lines) {
        painter.drawLine(toWidget(line.p1() + offset), toWidget(line.p2() + offset));
      }
      const bool endDragged = m_drag == Drag::SketchEnd && m_dragMoved && a.id == m_dragView && !m_dragCorner;
      QPen dashed(kSelected, 1.5, Qt::DashLine);
      dashed.setCosmetic(true);
      if (endDragged && ends.size() == 2) {
        painter.setPen(dashed);
        painter.drawLine(toWidget(ends[1 - std::clamp(m_dragHandle, 0, 1)]), toWidget(m_dragTo));
      } else if (endDragged && ends.size() == 3) {
        painter.setPen(dashed);
        painter.drawLine(toWidget(ends[0]), toWidget(m_dragTo));
      } else if (endDragged && ends.size() == 5) {
        // A circle: moved by its centre, or about it through the quadrant.
        const bool moved = m_dragHandle == 0;
        const QPointF centre = moved ? m_dragTo : ends[0];
        const double r = (moved ? a.arcRadius : distance(ends[0], m_dragTo)) * m_zoom;
        painter.setPen(dashed);
        painter.drawEllipse(toWidget(centre), r, r);
      }
      if (selected && selectionSize() == 1 && m_pick == SheetPick::None && !dragged) {
        QPen edge(themeColor(ColorRole::Handle, false).darker(140), 1.0);
        edge.setCosmetic(true);
        painter.setPen(edge);
        painter.setBrush(themeColor(ColorRole::Handle, false));
        const double h = kHandlePixels;
        for (qsizetype i = ends.size() == 3 ? 1 : 0; i < ends.size(); ++i) {
          const QPointF place = endDragged && i == m_dragHandle ? m_dragTo : ends[i];
          painter.drawRect(QRectF(toWidget(place) - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
        }
        painter.setBrush(Qt::NoBrush);
      }
      // A drawn rectangle selected (mitcad#5357): a handle on each corner,
      // drawn with its first side; while one is dragged, where its sides
      // go.
      const QList<int> rectangle = selected && m_pick == SheetPick::None && !dragged ? selectedRectangle() : QList<int>();
      if (!rectangle.isEmpty() && rectangle.first() == a.id) {
        QVector<QPointF> corners = cornersOf(rectangle);
        const bool cornerDragged = m_drag == Drag::SketchEnd && m_dragMoved && m_dragCorner && a.id == m_dragView;
        if (cornerDragged && corners.size() == 4) {
          corners = rectangleCornerMoved(corners, m_dragHandle, m_dragTo);
          QPolygonF outline;
          for (const QPointF& corner : std::as_const(corners)) {
            outline << toWidget(corner);
          }
          painter.setPen(dashed);
          painter.drawPolygon(outline);
        }
        QPen edge(themeColor(ColorRole::Handle, false).darker(140), 1.0);
        edge.setCosmetic(true);
        painter.setPen(edge);
        painter.setBrush(themeColor(ColorRole::Handle, false));
        const double h = kHandlePixels;
        for (const QPointF& corner : std::as_const(corners)) {
          painter.drawRect(QRectF(toWidget(corner) - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
        }
        painter.setBrush(Qt::NoBrush);
      }
    } else if (!previewOnly) {
      painter.drawRect(drawn);
      // A page of the Notebook selected alone (mitcad#8137): a handle on
      // each place that resizes its frame.
      if (selected && isNotebookPage(a) && selectionSize() == 1 && m_pick == SheetPick::None && !dragged) {
        QPen edge(themeColor(ColorRole::Handle, false).darker(140), 1.0);
        edge.setCosmetic(true);
        painter.setPen(edge);
        painter.setBrush(themeColor(ColorRole::Handle, false));
        const double h = kHandlePixels;
        const QRectF frame = widgetBox(a.box);
        for (const QPointF& place : {QPointF(frame.right(), frame.center().y()),
                                     QPointF(frame.center().x(), frame.bottom()), frame.bottomRight()}) {
          painter.drawRect(QRectF(place - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
        }
        painter.setBrush(Qt::NoBrush);
      }
    }
    if (snappedDrag) {
      paintSnapHint(painter, drawn.topRight(), m_snapHint);
    }
  }
  // What a click would pick under the pointer, light (mitcad#725), and
  // what an annotation tool picked so far, in the handles' orange
  // (mitcad#1041: what is under the pointer in the hover role's colour). Each
  // line, circle or arc as wide as the line it marks and a little more,
  // see-through so that the line shows under it (mitcad#1618).
  QColor hoverMark = themeColor(ColorRole::Hover, false);
  hoverMark.setAlpha(kMarkAlpha);
  QColor pickMark = themeColor(ColorRole::Handle, false);
  pickMark.setAlpha(kMarkAlpha);
  QPen mark(hoverMark, kHoverMarkWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
  mark.setCosmetic(true);
  painter.setBrush(Qt::NoBrush);
  // From below: what Re-attach has not confirmed yet (mitcad#7753), in the
  // hover's color, the hover's own, and the picks made, which stay whole
  // where they lie on one of the others.
  QJsonArray marks;
  QJsonArray made;
  for (const QJsonValue& value : m_pickMarks) {
    (value.toObject().value(QStringLiteral("pending")).toBool() ? marks : made).append(value);
  }
  const qsizetype pending = marks.size();
  for (const QJsonValue& value : m_hoverMarks) {
    marks.append(value);
  }
  const qsizetype unpicked = marks.size();
  for (const QJsonValue& value : std::as_const(made)) {
    marks.append(value);
  }
  for (qsizetype i = 0; i < marks.size(); ++i) {
    const bool picked = i >= unpicked;
    const QJsonObject item = marks.at(i).toObject();
    // The one a click replaces or Enter keeps: wider.
    const double wider = i < pending && item.value(QStringLiteral("asked")).toBool() ? kAskedMarkMargin : 0.0;
    mark.setColor(picked ? pickMark : hoverMark);
    mark.setWidthF(markWidth(item, picked) + 2.0 * wider);
    painter.setPen(mark);
    if (item.contains(QStringLiteral("outline"))) {
      // A line of the body the hover's pick is on (mitcad#1691), under
      // the pick's own mark and narrower.
      QPen outline(hoverMark, kOutlineMarkWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
      outline.setCosmetic(true);
      painter.setPen(outline);
      QPolygonF points;
      for (const QJsonValue& p : item.value(QStringLiteral("outline")).toArray()) {
        points.append(toWidget(pointOf(p)));
      }
      painter.drawPolyline(points);
    } else if (item.contains(QStringLiteral("line"))) {
      const QJsonArray line = item.value(QStringLiteral("line")).toArray();
      painter.drawLine(toWidget(pointOf(line.at(0))), toWidget(pointOf(line.at(1))));
    } else if (item.contains(QStringLiteral("circle"))) {
      const QJsonObject circle = item.value(QStringLiteral("circle")).toObject();
      const double r = circle.value(QStringLiteral("radius")).toDouble() * m_zoom;
      painter.drawEllipse(toWidget(pointOf(circle.value(QStringLiteral("center")))), r, r);
    } else if (item.contains(QStringLiteral("arc"))) {
      // An arc picked (mitcad#717: not its whole circle).
      const QJsonObject arc = item.value(QStringLiteral("arc")).toObject();
      const QPointF c = pointOf(arc.value(QStringLiteral("center")));
      const double r = arc.value(QStringLiteral("radius")).toDouble();
      const double start = arc.value(QStringLiteral("start")).toDouble();
      const double end = arc.value(QStringLiteral("end")).toDouble();
      QPolygonF points;
      for (int step = 0; step <= 32; ++step) {
        const double a = start + (end - start) * step / 32.0;
        points.append(toWidget(QPointF(c.x() + r * std::cos(a), c.y() + r * std::sin(a))));
      }
      painter.drawPolyline(points);
    } else if (item.contains(QStringLiteral("polyline"))) {
      // A circle seen tilted (mitcad#6148): the ellipse the view draws, an
      // arc's part of it.
      QPolygonF points;
      for (const QJsonValue& p : item.value(QStringLiteral("polyline")).toArray()) {
        points.append(toWidget(pointOf(p)));
      }
      if (item.value(QStringLiteral("closed")).toBool()) {
        painter.drawPolygon(points);
      } else {
        painter.drawPolyline(points);
      }
    } else if (item.contains(QStringLiteral("point"))) {
      // A corner or a centre: filled, ringed in the paper's white so that
      // it shows on the lines that end there (mitcad#1338: an unfilled
      // circle of 4 pixels went unnoticed on a high-DPI screen).
      painter.save();
      QColor fill = mark.color();
      fill.setAlpha(230);
      QPen ring(QColor(Qt::white), 1.5);
      ring.setCosmetic(true);
      painter.setPen(ring);
      painter.setBrush(fill);
      const double radius = kCornerMarkerRadius + wider;
      painter.drawEllipse(toWidget(pointOf(item.value(QStringLiteral("point")))), radius, radius);
      painter.restore();
    }
  }
  painter.restore();
}

bool DrawingSheetView::paintImage(QPainter& painter, const QString& base64, const QString& format,
                                  const QRectF& box) const {
  // The box on the sheet (y up) as a rectangle in the widget (y down).
  const QRectF target = QRectF(toWidget(QPointF(box.left(), box.top() + box.height())),
                               toWidget(QPointF(box.left() + box.width(), box.top())))
                            .normalized();
  if (target.width() < 1.0 || target.height() < 1.0) {
    return true;
  }
  const auto fitted = [&target](double aspect) {
    if (!(aspect > 0.0)) {
      return target;
    }
    double w = target.width();
    double h = target.height();
    if (w / h > aspect) {
      w = h * aspect;
    } else {
      h = w / aspect;
    }
    return QRectF(target.center().x() - w / 2.0, target.center().y() - h / 2.0, w, h);
  };
  if (format == QStringLiteral("svg")) {
    QSvgRenderer renderer(QByteArray::fromBase64(base64.toLatin1()));
    if (!renderer.isValid()) {
      return false;
    }
    const QSizeF size = renderer.viewBoxF().size();
    renderer.render(&painter, fitted(size.height() > 0.0 ? size.width() / size.height() : 0.0));
    return true;
  }
  auto cached = m_imageCache.constFind(base64);
  if (cached == m_imageCache.constEnd()) {
    // A few images at most: the cache is cleared rather than grown on.
    if (m_imageCache.size() > 16) {
      m_imageCache.clear();
    }
    cached = m_imageCache.insert(base64, QImage::fromData(QByteArray::fromBase64(base64.toLatin1())));
  }
  const QImage& image = cached.value();
  if (image.isNull()) {
    return false;
  }
  painter.save();
  painter.setRenderHint(QPainter::SmoothPixmapTransform);
  painter.drawImage(fitted(static_cast<double>(image.width()) / image.height()), image);
  painter.restore();
  return true;
}

void DrawingSheetView::paintBlockEditor(QPainter& painter) const {
  const TitleBlockEditor& editor = *m_blockEditor;
  const QPointF origin = editor.origin();
  const auto at = [this, &origin](const QPointF& block) { return toWidget(origin + block); };
  // A box of the block (y up) as a widget rectangle.
  const auto rectOf = [&at](const QRectF& box) {
    return QRectF(at(QPointF(box.left(), box.top() + box.height())), at(QPointF(box.left() + box.width(), box.top())))
        .normalized();
  };
  painter.save();
  const QRectF block = rectOf(QRectF(0.0, 0.0, editor.width(), editor.height()));
  painter.fillRect(block, Qt::white);
  // The grid, where its points are apart enough to see.
  const double step = editor.grid() * m_zoom;
  if (step >= 6.0) {
    painter.setPen(QPen(kGridPoint, 1.0));
    for (double x = 0.0; x <= editor.width() + 1e-9; x += editor.grid()) {
      for (double y = 0.0; y <= editor.height() + 1e-9; y += editor.grid()) {
        painter.drawPoint(at(QPointF(x, y)));
      }
    }
  }
  // The images, then the cells, the lines and the outline.
  const auto selected = [&editor](TitleBlockEditor::Kind kind, int index) {
    return editor.selectedKind() == kind && editor.selectedIndex() == index;
  };
  for (int i = 0; i < static_cast<int>(editor.images().size()); ++i) {
    const BlockImage& image = editor.images().at(i);
    const QRectF box(origin + image.box.topLeft(), image.box.size());
    paintImage(painter, image.data, image.format, box);
    QPen dashed(selected(TitleBlockEditor::Kind::Image, i) ? kSelected : kHovered, 1.0, Qt::DashLine);
    dashed.setCosmetic(true);
    painter.setPen(dashed);
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(rectOf(image.box));
  }
  const auto face = [this](double capHeight, const FieldStyle& style) {
    QFont font(QStringLiteral("Helvetica"));
    font.setStyleHint(QFont::SansSerif);
    font.setPixelSize(std::max(1, static_cast<int>(std::lround(capHeight / kCapHeight * m_zoom))));
    // Its Bold, Italic and Underline (mitcad#5430).
    font.setBold(style.bold);
    font.setItalic(style.italic);
    font.setUnderline(style.underline);
    return font;
  };
  for (int i = 0; i < static_cast<int>(editor.fields().size()); ++i) {
    const BlockField& field = editor.fields().at(i);
    const QRectF cell = rectOf(field.cell);
    const bool on = selected(TitleBlockEditor::Kind::Field, i);
    QPen pen(on ? kSelected : kHovered, on ? 2.0 : 1.0, on ? Qt::SolidLine : Qt::DashLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    painter.setBrush(on ? QColor(kSelected.red(), kSelected.green(), kSelected.blue(), 30) : QColor(Qt::transparent));
    painter.drawRect(cell);
    painter.setPen(Qt::black);
    // As the model writes them: the label small at the cell's top, the
    // text (its names in braces as typed) at its bottom, each 1.5 mm off
    // its left or right edge or in its middle (mitcad#4505: the field's
    // Align), the label as high as its Label Height.
    const auto aligned = [&](const QString& text, double y) {
      const double width = QFontMetricsF(painter.font()).horizontalAdvance(text) / m_zoom;
      double x = field.cell.left() + 1.5;
      if (field.align == FieldAlign::Center) {
        x = field.cell.left() + (field.cell.width() - width) / 2.0;
      } else if (field.align == FieldAlign::Right) {
        x = field.cell.left() + field.cell.width() - 1.5 - width;
      }
      painter.drawText(at(QPointF(x, y)), text);
    };
    const double labelLetters = field.labelHeight > 0.0 ? field.labelHeight : 2.0;
    if (!field.label.isEmpty() && labelLetters * m_zoom >= 3.0) {
      painter.setFont(face(labelLetters, field.labelStyle));
      aligned(field.label, field.cell.top() + field.cell.height() - 1.5 - labelLetters);
    }
    const double letters = field.height > 0.0 ? field.height : 3.5;
    if (!field.text.isEmpty() && letters * m_zoom >= 3.0) {
      painter.setFont(face(letters, field.style));
      aligned(field.text, field.cell.top() + 2.0);
    }
  }
  // Each line with its Width, Pattern and Pattern Scale (mitcad#6007), as
  // the sheet draws it after Done: the sheet's pen of that style, its
  // width in pixels here (the dashes go with it); the selected one in the
  // selection's color, solid.
  for (int i = 0; i < static_cast<int>(editor.lines().size()); ++i) {
    const QLineF& line = editor.lines().at(i);
    const bool on = selected(TitleBlockEditor::Kind::Line, i);
    QPen pen(kSelected, 3.0);
    pen.setCosmetic(true);
    if (!on) {
      const BlockLineStyle style =
          i < static_cast<int>(editor.lineStyles().size()) ? editor.lineStyles().at(i) : BlockLineStyle();
      pen = sheetPen(m_pens, blockLinePen(style), m_zoom, false, style.patternScale);
      pen.setWidthF(pen.widthF() * m_zoom);
      pen.setColor(Qt::black);
    }
    painter.setPen(pen);
    painter.drawLine(at(line.p1()), at(line.p2()));
  }
  QPen outline(Qt::black, std::max(1.0, 0.5 * m_zoom));
  outline.setCosmetic(true);
  painter.setPen(outline);
  painter.setBrush(Qt::NoBrush);
  painter.drawRect(block);
  // A tool's first click: its line or box to the pointer; the point a
  // click would take.
  QPen band(kSelected, 1.5, Qt::DashLine);
  band.setCosmetic(true);
  painter.setPen(band);
  if (const std::optional<QPointF> first = editor.firstPoint()) {
    if (editor.tool() == TitleBlockEditor::Tool::Line) {
      painter.drawLine(at(*first), at(editor.pointer()));
    } else {
      painter.drawRect(QRectF(at(*first), at(editor.pointer())).normalized());
    }
  }
  if (editor.tool() != TitleBlockEditor::Tool::Select && m_pointerIn) {
    painter.setBrush(kSelected);
    painter.drawEllipse(at(editor.pointer()), 3.0, 3.0);
  }
  // The selected item's handles (mitcad#4505): a square on each end of a
  // line, on each corner and edge's middle of a cell or an image, in the
  // handles' color (docs/ui-conventions.md, Handles in the view); a drag
  // on one resizes the item.
  const QVector<std::pair<BlockHandle, QPointF>> grips = editor.handles();
  if (!grips.isEmpty()) {
    QPen edge(themeColor(ColorRole::Handle, false).darker(140), 1.0);
    edge.setCosmetic(true);
    painter.setPen(edge);
    painter.setBrush(themeColor(ColorRole::Handle, false));
    const double h = kHandlePixels;
    for (const auto& grip : grips) {
      painter.drawRect(QRectF(at(grip.second) - QPointF(h / 2.0, h / 2.0), QSizeF(h, h)));
    }
  }
  painter.restore();
}

void DrawingSheetView::paintItems(QPainter& painter, const QJsonArray& groups, const QString& hiddenGroup,
                                  const ShadeFrame* frame) const {
  // The widget's own coordinates as the painter has them (the sheet's
  // picture's are moved by its margin, mitcad#3390).
  const QTransform widgetTransform = painter.worldTransform();
  // Lines in sheet millimetres: the painter scaled, y up.
  painter.save();
  painter.translate(m_origin);
  painter.scale(m_zoom, -m_zoom);
  // A view whose new scale the model works out (mitcad#1997): its group's
  // lines scaled about its place, lighter.
  struct Scaled {
    QPointF place;
    double factor = 1.0;
  };
  QHash<QString, Scaled> scaled;
  for (auto it = m_updating.cbegin(); it != m_updating.cend(); ++it) {
    if (const SheetView* v = view(it.key())) {
      const QString group = v->json.value(QStringLiteral("group")).toString();
      if (!group.isEmpty()) {
        scaled.insert(group, Scaled{pointOf(v->json.value(QStringLiteral("place"))), it.value()});
      }
    }
  }
  bool dim = false;
  // The group's ink: the paper's (black on the white paper, mitcad#5227),
  // or an annotation's own color (mitcad#3188); its texts' apart from it
  // (mitcad#5680).
  const QColor paperInk = draftInk(m_paper);
  QColor ink = paperInk;
  QColor textInk = paperInk;
  const auto withPen = [&](const QString& name, bool centerMark, double dashScale = 1.0) {
    QPen pen = sheetPen(m_pens, name, m_zoom, centerMark, dashScale);
    pen.setColor(dim ? kUpdatingInk : ink);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
  };
  struct Label {
    QPointF at;
    double height;
    double width; // the model's (mm), 0 or less: none (mitcad#4412)
    double angle;
    QString anchor;
    QString text;
    QColor color;
    bool bold = false; // a styled header or text (mitcad#5247, mitcad#5430)
    bool italic = false;
  };
  QVector<Label> labels;
  // The title block editor's block is painted over the sheet instead of the
  // model's (mitcad#1625).
  const auto shown = [this, &hiddenGroup](const QJsonValue& value) {
    const QJsonObject group = value.toObject();
    return (hiddenGroup.isEmpty() || group.value(QStringLiteral("id")).toString() != hiddenGroup) &&
           (m_blockEditor == nullptr || group.value(QStringLiteral("class")).toString() != QStringLiteral("title-block"));
  };
  // A title block's images first, under its lines (mitcad#1625), in the
  // widget's own coordinates: upright.
  painter.save();
  painter.setWorldTransform(widgetTransform);
  for (const QJsonValue& groupValue : groups) {
    if (!shown(groupValue)) {
      continue;
    }
    for (const QJsonValue& itemValue : groupValue.toObject().value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = itemValue.toObject();
      if (item.contains(QStringLiteral("image"))) {
        const QPointF at = pointOf(item.value(QStringLiteral("at")));
        const QPointF size = pointOf(item.value(QStringLiteral("size")));
        paintImage(painter, item.value(QStringLiteral("image")).toString(),
                   item.value(QStringLiteral("format")).toString(), QRectF(at, QSizeF(size.x(), size.y())));
      }
    }
  }
  painter.restore();
  for (const QJsonValue& groupValue : groups) {
    if (!shown(groupValue)) {
      continue;
    }
    const QJsonObject group = groupValue.toObject();
    const QString id = group.value(QStringLiteral("id")).toString();
    const bool centerMark = group.value(QStringLiteral("class")).toString() == QStringLiteral("center-mark");
    const auto found = scaled.constFind(id);
    dim = found != scaled.cend();
    ink = groupInk(group, paperInk);
    textInk = groupTextInk(group, paperInk);
    // Faded beside an edit in place or on a locked layer (mitcad#6137).
    const int alpha = groupAlpha(group);
    ink.setAlpha(alpha);
    textInk.setAlpha(alpha);
    const QPointF place = dim ? found->place : QPointF();
    const double factor = dim ? found->factor : 1.0;
    // Its shaded layer under its lines (mitcad#4558).
    if (frame != nullptr) {
      const QString slot = m_layeredGroups.value(id);
      const auto layer = slot.isEmpty() ? m_shadeLayers.constEnd() : m_shadeLayers.constFind(slot);
      if (layer != m_shadeLayers.constEnd() && !layer->image.isNull()) {
        painter.save();
        painter.setWorldTransform(widgetTransform);
        paintShadeLayerOf(painter, *layer, dim, place, factor);
        painter.restore();
      }
    }
    if (dim) {
      painter.save();
      painter.translate(place);
      painter.scale(factor, factor);
      painter.translate(-place);
    }
    for (const QJsonValue& itemValue : group.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = itemValue.toObject();
      const QString pen = item.value(QStringLiteral("pen")).toString();
      if (item.contains(QStringLiteral("line"))) {
        const QJsonArray line = item.value(QStringLiteral("line")).toArray();
        // A title block line's Pattern Scale (mitcad#6007).
        withPen(pen, centerMark, item.value(QStringLiteral("dash_scale")).toDouble(1.0));
        painter.drawLine(pointOf(line.at(0)), pointOf(line.at(1)));
      } else if (item.contains(QStringLiteral("arc"))) {
        const QJsonObject arc = item.value(QStringLiteral("arc")).toObject();
        const QPointF c = pointOf(arc.value(QStringLiteral("center")));
        const double r = arc.value(QStringLiteral("radius")).toDouble();
        const double start = arc.value(QStringLiteral("start")).toDouble();
        const double end = arc.value(QStringLiteral("end")).toDouble();
        withPen(pen, centerMark);
        QPainterPath path;
        path.moveTo(c.x() + r * std::cos(start), c.y() + r * std::sin(start));
        // Counter-clockwise on the sheet, whose y runs up here as in the
        // painter's turned coordinates: arcTo's angles run the other way.
        path.arcTo(QRectF(c.x() - r, c.y() - r, 2.0 * r, 2.0 * r), -start * 180.0 / kPi,
                   -(end - start) * 180.0 / kPi);
        painter.drawPath(path);
      } else if (item.contains(QStringLiteral("polyline"))) {
        withPen(pen, centerMark);
        const QPolygonF points = polygonOf(item.value(QStringLiteral("polyline")));
        if (item.value(QStringLiteral("closed")).toBool()) {
          painter.drawPolygon(points);
        } else {
          painter.drawPolyline(points);
        }
      } else if (item.contains(QStringLiteral("fill"))) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(dim ? kUpdatingInk : ink);
        painter.drawPolygon(polygonOf(item.value(QStringLiteral("fill"))));
      } else if (item.contains(QStringLiteral("shade"))) {
        // Outlined in its own paint, a hair wide (at least most of a pixel),
        // so that no seam of the paper shows between neighbouring faces;
        // the view's lines cover what it adds at the outline.
        const QBrush paint = shadeBrush(item, dim);
        QPen seam(paint, std::max(0.06, 0.75 / std::max(m_zoom, 1e-6)));
        seam.setJoinStyle(Qt::RoundJoin);
        painter.setPen(seam);
        painter.setBrush(paint);
        painter.drawPolygon(polygonOf(item.value(QStringLiteral("shade"))));
      } else if (item.contains(QStringLiteral("text"))) {
        // Written in the widget's coordinates below: scaled here.
        const QPointF at = pointOf(item.value(QStringLiteral("at")));
        labels.append({place + (at - place) * factor, item.value(QStringLiteral("height")).toDouble() * factor,
                       item.value(QStringLiteral("width")).toDouble(-1.0) * factor,
                       item.value(QStringLiteral("angle")).toDouble(), item.value(QStringLiteral("anchor")).toString(),
                       item.value(QStringLiteral("text")).toString(), dim ? kUpdatingInk : textInk,
                       item.value(QStringLiteral("bold")).toBool(), item.value(QStringLiteral("italic")).toBool()});
      }
    }
    if (dim) {
      painter.restore();
    }
  }
  painter.restore();
  // Texts upright in the widget's own coordinates, at their size on the
  // paper and as wide as the model lays them out (mitcad#4412: a font
  // wider than Helvetica's advances, or hinted wider at a small size, ran
  // a dimension's value into its tolerance stack, laid out after it).
  for (const Label& label : std::as_const(labels)) {
    const double pixels = label.height / kCapHeight * m_zoom;
    if (pixels < 2.0) {
      continue; // too small to read
    }
    const SheetTextFace face =
        sheetTextFace(label.text, pixels, label.width * m_zoom, painter.device(), label.bold, label.italic);
    painter.setFont(face.font);
    double x = 0.0;
    if (label.anchor == QStringLiteral("middle")) {
      x = -face.advance / 2.0;
    } else if (label.anchor == QStringLiteral("end")) {
      x = -face.advance;
    }
    painter.save();
    painter.setPen(label.color);
    painter.translate(toWidget(label.at));
    painter.rotate(-label.angle * 180.0 / kPi);
    painter.translate(x, 0.0);
    painter.scale(face.stretchX, face.stretchY);
    painter.drawText(QPointF(0.0, 0.0), label.text);
    painter.restore();
  }
}

// A sheet closed and opened again says where it is again, even in the
// same place: the tests wait for its place after opening a drawing.
void DrawingSheetView::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  setDraggedCallout({});
  // A press held on a hidden sheet opens no pick list (mitcad#3190).
  disarmHold();
  m_holdTaken = false;
  // A 3D mouse motion stops with the sheet (mitcad#3132).
  if (m_spaceMouse.moving()) {
    m_spaceMouse = SpaceMouseRates();
    endSpaceMouse();
  }
  m_loggedPlaces.clear();
}

void DrawingSheetView::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  logPlaces();
}

void DrawingSheetView::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  // Only its bottom edge moved (the command line's strip, mitcad#5381):
  // the sheet keeps its zoom and its place on the screen. The layouts may
  // take the strip's change in more than one resize: the hold lasts until
  // they have settled, a moment after the last of them.
  const QSize before = event->oldSize();
  if (m_holdPlace) {
    if (before.isValid() && before.width() == width() && before.height() != height()) {
      qDebug().noquote() << QStringLiteral("Drawing sheet kept in place: %1 px lower edge")
                                .arg(height() - before.height());
      constexpr int kStripSettleMs = 250;
      ++m_holdSettling;
      QTimer::singleShot(kStripSettleMs, this, [this] {
        if (--m_holdSettling == 0) {
          m_holdPlace = false;
        }
      });
      logPlaces();
      return;
    }
    m_holdPlace = false;
  }
  if (m_fitted) {
    fit();
  } else {
    logPlaces();
  }
}

void DrawingSheetView::mousePressEvent(QMouseEvent* event) {
  // A drafting command asks for a point (mitcad#4738): a left click gives
  // the snapped point to the command line, which keeps the keys. Said before
  // the point is given (mitcad#7274): what it runs may take long enough for
  // its progress dialog, and the release then comes while this press is
  // still at work, or never. A press left marked would take the next
  // click's release, and the drag that click began would take the one after.
  if (event->button() == Qt::LeftButton) {
    m_draftPressed = m_pick == SheetPick::None && m_blockEditor == nullptr && m_draftHooks.press != nullptr;
    if (m_draftPressed) {
      if (m_draftHooks.press(toSheet(event->position()), 1.0 / m_zoom, event->modifiers())) {
        return;
      }
      m_draftPressed = false;
    }
  }
  setFocus(Qt::MouseFocusReason);
  // Another press (another button too): a held press lists nothing; a
  // tool's left press arms it again below (mitcad#3190).
  disarmHold();
  // A press of another button ends what the last right press was: the
  // menu asked for after it is the menu again (mitcad#5674: a right click
  // that answered a tool left this set, and the annotation's menu asked
  // for later opened nothing).
  m_rightPressTool = false;
  if (event->button() == Qt::RightButton) {
    // While a tool picks, a right click is its Esc on the release, as in a
    // sketch (mitcad#1404); with no tool, contextMenuEvent opens the menu.
    // A left drag under way keeps its state. A drafting command that runs
    // likewise (mitcad#7453).
    m_rightPressTool = m_pick != SheetPick::None || draftRuns();
    m_rightPressAt = event->position();
    return;
  }
  const QPointF at = toSheet(event->position());
  m_dragMoved = false;
  m_dragSnapped = false;
  m_viewDragSnapped = false;
  m_dragTip = false;
  m_dragCancelled = false;
  m_loggedBalloonPreview.clear();
  setDraggedCallout({});
  if (event->button() == Qt::MiddleButton) {
    m_drag = Drag::Pan;
    m_dragFrom = event->position();
    m_middlePressAt = event->position(); // a click when it moves no further (mitcad#5674)
    return;
  }
  if (event->button() != Qt::LeftButton) {
    return;
  }
  // The title block editor's clicks and drags (mitcad#1625).
  if (m_blockEditor != nullptr) {
    const QString what = m_blockEditor->press(at, std::max(0.5, 5.0 / m_zoom));
    if (!what.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Title block %1").arg(what);
    }
    emit titleBlockEdited();
    update();
    return;
  }
  const int under = viewAt(at);
  // A tool's first click on a view it makes no view from (mitcad#6960):
  // the press is all there is of it, its release picks nothing.
  if (under != 0 && m_pick != SheetPick::None && !m_placing && m_picks.points.isEmpty() && m_parentRefused &&
      m_parentRefused(under)) {
    m_dragCancelled = true;
    update();
    return;
  }
  switch (m_pick) {
  case SheetPick::None: {
    // An annotation before the view it is on: it is the smaller.
    const int note = annotationAt(at);
    m_dragSelection = false;
    m_shiftToggle = false;
    // A drafting entity of the paper space, a placed symbol, or a grip of
    // one (mitcad#7453): it selects, and a drag moves it.
    if (note == 0 && m_draftHooks.take && !ownHandleAt(at) &&
        m_draftHooks.take(at, 1.0 / m_zoom, event->modifiers())) {
      m_drag = Drag::Draft;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // Ctrl+click: into the selection, or out of it (mitcad#725); a Ctrl
    // drag on the blank sheet adds what its box takes (mitcad#3651).
    // Shift as Ctrl (mitcad#3893), but its click on an item toggles it on
    // the release, so that a Shift drag still moves it freely.
    const bool ctrl = event->modifiers().testFlag(Qt::ControlModifier);
    const bool shift = event->modifiers().testFlag(Qt::ShiftModifier);
    if (ctrl || shift) {
      if (note == 0 && under == 0) {
        m_drag = Drag::Box;
        m_boxAdds = true;
        m_dragFrom = at;
        m_dragOffset = QPointF();
        break;
      }
      if (ctrl) {
        // An edge of the view under the pointer (mitcad#5933): into the
        // edges Edit Line… changes at once, the selection as it was.
        if (note == 0 && under != 0 && m_edgeToggle && m_edgeToggle(under, at)) {
          break;
        }
        toggleSelected(note != 0 ? 0 : under, note);
        break;
      }
      m_shiftToggle = true;
    }
    // A selected table's selected column's right border (mitcad#4704): a
    // drag sets the column's width; the rest of the table moves it.
    if (!m_shiftToggle && tableBorderAt(at, &m_dragBorder)) {
      m_drag = Drag::TableColumn;
      m_dragView = m_tableColumnAnnotation;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // The outer edge of the text of the note selected alone (mitcad#8119): a
    // drag sets its width; the rest of the note moves it.
    if (!m_shiftToggle && noteEdgeAt(at, &m_dragBorder, &m_dragRight)) {
      m_drag = Drag::NoteEdge;
      m_dragView = m_selectedAnnotation;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // An edge or the corner of the frame of the page of the Notebook
    // selected alone (mitcad#8137): a drag resizes it; the rest moves it.
    if (!m_shiftToggle && pageFrameAt(at, &m_dragRight, &m_dragLower)) {
      m_drag = Drag::PageFrame;
      m_dragView = m_selectedAnnotation;
      m_dragFrame = pageFrame();
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // A selected custom table's selected row's lower border (mitcad#5430):
    // a drag sets the row's height.
    if (!m_shiftToggle && tableRowBorderAt(at, &m_dragBorder)) {
      m_drag = Drag::TableRow;
      m_dragView = m_tableRowAnnotation;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // A cell of the custom table selected alone (mitcad#5430): its panel
    // shows the cell; a drag from it still moves the table.
    if (!m_shiftToggle && note != 0 && note == m_selectedAnnotation && selectionSize() == 1) {
      int row = 0;
      int column = 0;
      const SheetAnnotation* table = annotation(note);
      if (table != nullptr && customTableCell(*table, at, &row, &column)) {
        qDebug().noquote() << QStringLiteral("Drawing table %1 cell %2,%3 chosen").arg(note).arg(row + 1).arg(column + 1);
        emit tableCellChosen(note, row, column);
      }
    }
    // A selected line's or arc's end handle (mitcad#5003): a drag moves
    // that end alone, the other kept; with Shift held too, freely as with
    // Alt, toggling nothing.
    // A selected circle's centre or quadrant grip (mitcad#5357): a drag
    // moves it or sets its radius.
    if (const int end = sketchEndAt(at); end >= 0) {
      const QVector<QPointF> points = sketchGrips(*annotation(m_selectedAnnotation));
      m_shiftToggle = false;
      m_drag = Drag::SketchEnd;
      m_dragCorner = false;
      m_dragView = m_selectedAnnotation;
      m_dragHandle = end;
      m_dragFrom = at;
      m_dragTo = points.value(end, at);
      m_dragOffset = QPointF();
      break;
    }
    // A selected drawn rectangle's corner handle (mitcad#5357): a drag
    // moves that corner, the opposite one kept, its sides along the sheet;
    // with Shift held too, freely as with Alt, toggling nothing.
    if (const int corner = rectangleCornerAt(at); corner >= 0) {
      const QList<int> sides = selectedRectangle();
      m_shiftToggle = false;
      m_drag = Drag::SketchEnd;
      m_dragCorner = true;
      m_dragView = sides.first();
      m_dragHandle = corner;
      m_dragFrom = at;
      m_dragTo = cornersOf(sides).value(corner, at);
      m_dragOffset = QPointF();
      break;
    }
    // A selected section's line on its parent (mitcad#3954): a drag on one
    // of its handles moves a corner or a leg of its cut, or an arrow along
    // its end leg. With Shift held a corner or a leg is dragged too, freely
    // as with Alt, and toggles nothing (mitcad#4103); an arrow is not.
    int handleIndex = 0;
    Drag handle = cutHandleAt(at, &handleIndex);
    if (m_shiftToggle && handle == Drag::Arrow) {
      handle = Drag::None;
    }
    if (handle != Drag::None) {
      m_shiftToggle = false;
      m_drag = handle;
      m_dragView = m_selected;
      m_dragHandle = handleIndex;
      m_dragFrom = at;
      m_dragTo = at;
      m_cutGridded = false;
      m_cutSnapped = false;
      m_cutAngle = -1.0;
      m_dragOffset = QPointF();
      // The edge its line starts on, under the corner next to the one
      // dragged (mitcad#6983).
      m_edgeDirection.reset();
      if (const SheetView* cut = view(m_dragView);
          handle == Drag::CutCorner && cut != nullptr && cut->cutCorners.size() >= 2 && m_edgeDirectionAt) {
        const qsizetype last = cut->cutCorners.size() - 1;
        if (handleIndex == 0 || handleIndex == last) {
          m_edgeDirectionAt(cut->parent, cut->cutCorners[handleIndex == 0 ? 1 : last - 1]);
        }
      }
      break;
    }
    // A selected detail's circle on its parent is dragged to move it.
    QPointF center;
    double radius = 0.0;
    if (!m_shiftToggle && selectionSize() == 1 && detailCircle(m_selected, &center, &radius) &&
        distance(at, center) <= radius) {
      m_drag = Drag::DetailCircle;
      m_dragView = m_selected;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // A view's label (mitcad#1909): a drag moves it from its place under
    // the view, a click selects the view.
    const int labelled = note == 0 ? labelAt(at) : 0;
    if (labelled != 0 && m_shiftToggle) {
      m_shiftToggle = false;
      toggleSelected(labelled, 0);
      break;
    }
    if (labelled != 0) {
      selectAnnotation(0);
      selectView(labelled);
      m_drag = Drag::Label;
      m_dragView = labelled;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // A section's letter on its parent's cutting line (mitcad#3466): a drag
    // moves it alone, a click selects its section view.
    int letterEnd = 0;
    const int lettered = note == 0 ? letterAt(at, &letterEnd) : 0;
    if (lettered != 0 && m_shiftToggle) {
      m_shiftToggle = false;
      toggleSelected(lettered, 0);
      break;
    }
    if (lettered != 0) {
      selectAnnotation(0);
      selectView(lettered);
      m_drag = Drag::Letter;
      m_dragView = lettered;
      m_dragLetter = letterEnd;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      break;
    }
    // One of several selected: a drag moves them all.
    const bool ofSeveral = selectionSize() > 1 && (note != 0 ? isSelectedAnnotation(note) : isSelectedView(under));
    if (note != 0) {
      if (ofSeveral) {
        m_dragSelection = true;
      } else if (!m_shiftToggle) {
        selectAnnotation(note);
        // A drawn rectangle (mitcad#5357): its four sides move together.
        m_dragSelection = selectionSize() > 1;
      }
      m_drag = Drag::Annotation;
      m_dragView = note;
      m_dragFrom = at;
      m_dragOffset = QPointF();
      // On a datum's triangle, a frame's arrow or a note's or a balloon's
      // arrowhead, alone: the drag slides its tip along its edge
      // (mitcad#1295, mitcad#3186).
      const SheetAnnotation* pressed = annotation(note);
      m_dragTip =
          !ofSeveral && pressed != nullptr && onTip(pressed->tip, at, std::max(0.8, 4.0 / m_zoom));
      break;
    }
    if (ofSeveral) {
      m_dragSelection = true;
    } else if (!m_shiftToggle) {
      selectAnnotation(0);
      selectView(under);
    }
    if (under != 0) {
      m_drag = Drag::View;
      m_dragView = under;
      m_dragFrom = at;
      m_dragOffset = QPointF();
    } else {
      // On the blank sheet: a drag selects with a box (mitcad#3651).
      m_drag = Drag::Box;
      m_boxAdds = false;
      m_dragFrom = at;
      m_dragOffset = QPointF();
    }
    break;
  }
  case SheetPick::OutOfView:
    if (under != 0) {
      m_drag = Drag::OutOfView;
      m_dragView = under;
      m_dragFrom = at;
    }
    break;
  case SheetPick::Picks:
    // An annotation tool's click comes on release; held still, its pick
    // list opens (mitcad#3190).
    armHold(event->position());
    break;
  default:
    break; // the clicks of the other tools come on release
  }
}

void DrawingSheetView::mouseMoveEvent(QMouseEvent* event) {
  // The press that opened the pick list (mitcad#3190): its moves ask no
  // hover; a press that moves is no hold.
  if (m_holdTaken) {
    if ((event->buttons() & Qt::LeftButton) != 0) {
      return;
    }
    m_holdTaken = false; // a release the sheet did not get
  }
  if (m_holdArmed && distance(event->position(), m_holdAt) > kHoldPixels) {
    disarmHold();
  }
  // Alt held while a tool or a drag takes the pointer places freely
  // (dragsFreely): its release opens no menu (mitcad#4101), also between
  // a tool's clicks.
  if (event->modifiers().testFlag(Qt::AltModifier) && (m_drag != Drag::None || followsPointer() || draftRuns())) {
    MenuBarReveal::instance().altUsedByGesture();
  }
  const QPointF at = toSheet(event->position());
  const bool wasIn = m_pointerIn;
  m_pointer = at;
  m_pointerIn = true;
  switch (m_drag) {
  case Drag::Pan: {
    const QPointF delta = event->position() - m_dragFrom;
    m_dragFrom = event->position();
    m_origin += delta;
    m_fitted = false;
    sheetMotion();
    return;
  }
  case Drag::View:
  case Drag::DetailCircle:
  case Drag::Annotation:
  case Drag::Label:
  case Drag::Letter:
    m_dragOffset = at - m_dragFrom;
    m_dragMoved = m_dragMoved || distance(m_dragOffset, QPointF()) * m_zoom > 3.0;
    // Where a dimension dragged alone snaps (mitcad#1173), or a leader's
    // text (mitcad#1294); Shift or Alt held: where it is dropped.
    if (draggedAlone()) {
      emit annotationDragged(m_dragView, m_dragOffset, dragsFreely(event->modifiers()));
    } else if (m_drag == Drag::View && !m_dragSelection && m_dragMoved && m_gridShown) {
      // A view dragged alone: its place on the grid (mitcad#4137).
      emit viewDragged(m_dragView, m_dragOffset, dragsFreely(event->modifiers()));
    } else if ((m_drag == Drag::Label || m_drag == Drag::Letter) && m_dragMoved && m_gridShown) {
      // A label or a letter: its anchor on the sheet's grid (mitcad#4635).
      emit labelDragged(m_dragView, m_drag == Drag::Letter ? m_dragLetter : -1, m_dragOffset,
                        dragsFreely(event->modifiers()));
    } else if (draggedTogether()) {
      // Several: by the grid's snap of the one under the pointer.
      emit selectionDragged(m_drag == Drag::View ? m_dragView : 0, m_drag == Drag::Annotation ? m_dragView : 0,
                            m_dragOffset, dragsFreely(event->modifiers()));
    }
    update();
    return;
  case Drag::Box:
  case Drag::TableColumn:
  case Drag::NoteEdge:
  case Drag::PageFrame:
  case Drag::TableRow:
    m_dragOffset = at - m_dragFrom;
    m_dragMoved = m_dragMoved || distance(m_dragOffset, QPointF()) * m_zoom > 3.0;
    update();
    return;
  case Drag::CutCorner:
  case Drag::CutLeg:
  case Drag::Depth:
  case Drag::Arrow: {
    // A section's line's handle (mitcad#3954): a corner or a leg snaps as
    // Section View's clicks do, to the parent's points, else on the grid
    // (mitcad#6124); Shift or Alt held: where it is dropped.
    m_dragOffset = at - m_dragFrom;
    m_dragMoved = m_dragMoved || distance(m_dragOffset, QPointF()) * m_zoom > 3.0;
    m_dragTo = at;
    if (m_drag != Drag::Arrow && m_dragMoved) {
      dragCutTo(at, dragsFreely(event->modifiers()));
    }
    // A viewing arrow in whole steps of the grid while Snap to Grid is on
    // (mitcad#5970); Shift or Alt held: as dragged.
    if (m_drag == Drag::Arrow) {
      m_arrowSnapBy = arrowSnap(dragsFreely(event->modifiers()));
    }
    update();
    return;
  }
  case Drag::SketchEnd: {
    // A drawn line's or arc's end handle (mitcad#5003): it snaps as
    // Line's clicks do; Shift or Alt held: where it is dropped.
    m_dragOffset = at - m_dragFrom;
    m_dragMoved = m_dragMoved || distance(m_dragOffset, QPointF()) * m_zoom > 3.0;
    if (m_dragMoved) {
      m_dragTo = sketchEndTarget(at, dragsFreely(event->modifiers()), nullptr);
    }
    update();
    return;
  }
  case Drag::OutOfView:
    m_dragMoved = m_dragMoved || distance(at, m_dragFrom) * m_zoom > 3.0;
    if (m_dragMoved && !previewBox().isNull()) {
      logPreview(QStringLiteral("view box"));
    }
    // The projected view's preview where it is dropped (mitcad#5931), on
    // the grid (mitcad#5970).
    emit viewPlacingMoved();
    logViewLanding(dragsFreely(event->modifiers()));
    update();
    return;
  case Drag::Draft:
    // A drafting entity or a grip (mitcad#7453): the drafting's snaps say
    // where it goes.
    m_dragOffset = at - m_dragFrom;
    m_dragMoved = m_dragMoved || distance(m_dragOffset, QPointF()) * m_zoom > 3.0;
    if (m_dragMoved && m_draftHooks.drag) {
      m_draftHooks.drag(at, 1.0 / m_zoom, event->modifiers());
    }
    update();
    return;
  case Drag::None:
    break;
  }
  // The title block editor follows the pointer (mitcad#1625).
  if (m_blockEditor != nullptr) {
    // The press's reach (mitcad#4505): a tool's point snaps to items
    // within it as its click does.
    m_blockEditor->moveTo(at, std::max(0.5, 5.0 / m_zoom));
    update();
    return;
  }
  // A drafting command asks for a point (mitcad#4738): where a click there
  // lands.
  if (m_pick == SheetPick::None && m_draftHooks.move &&
      m_draftHooks.move(at, 1.0 / m_zoom, event->modifiers())) {
    return;
  }
  // Over a selected table's column border that a drag resizes
  // (mitcad#4704): the resize cursor.
  if (m_pick == SheetPick::None) {
    TableBorder border;
    bool outer = true;
    const bool onBorder = tableBorderAt(at, &border) || noteEdgeAt(at, &border, &outer);
    // A custom table's selected row's lower border (mitcad#5430).
    const bool onRow = !onBorder && tableRowBorderAt(at, &border);
    // The frame of a page of the Notebook (mitcad#8137).
    bool right = false;
    bool lower = false;
    const Qt::CursorShape onFrame = !pageFrameAt(at, &right, &lower) ? Qt::ArrowCursor
                                    : right && lower                 ? Qt::SizeFDiagCursor
                                    : right                          ? Qt::SizeHorCursor
                                                                     : Qt::SizeVerCursor;
    if (onBorder != m_overTableBorder || onRow != m_overTableRow || onFrame != m_overPageFrame) {
      m_overTableBorder = onBorder;
      m_overTableRow = onRow;
      m_overPageFrame = onFrame;
      setCursor(onBorder ? Qt::SizeHorCursor : onRow ? Qt::SizeVerCursor : onFrame);
    }
  }
  const int under = viewAt(at);
  // What a tool that picks an annotation would take (mitcad#6963) shows
  // hovered as what a click selects does.
  const bool marksAnnotations =
      m_pick == SheetPick::None || m_pick == SheetPick::Annotation || m_pick == SheetPick::InspectionItem;
  const int note = marksAnnotations ? annotationAt(at) : 0;
  // A drafting entity of the paper space (mitcad#7453): it shows hovered,
  // not the view it lies on, as a click selects it.
  const bool draftHovered =
      m_draftHooks.hover &&
      m_draftHooks.hover(m_pick == SheetPick::None && note == 0 && !ownHandleAt(at) ? std::optional<QPointF>(at)
                                                                                    : std::nullopt,
                         1.0 / m_zoom);
  // Over a view's label its view shows hovered (mitcad#1909: a drag there
  // moves the label).
  int hovered = draftHovered                                                 ? 0
                : m_pick == SheetPick::None && under == 0 && note == 0 ? labelAt(at)
                                                                       : under;
  // Over a section's letter, its section view (mitcad#3466: a drag there
  // moves the letter).
  if (m_pick == SheetPick::None && note == 0 && !draftHovered) {
    const int lettered = letterAt(at, nullptr);
    if (lettered != 0) {
      hovered = lettered;
    }
  }
  // Where a tool's click would land on the grid (mitcad#4635).
  bool gridFirst = false;
  const std::optional<QPointF> gridded = gridClick(at, dragsFreely(event->modifiers()), &gridFirst);
  m_gridFirst = gridFirst;
  const bool hoverChanged =
      !wasIn || hovered != m_hovered || note != m_hoveredAnnotation || gridded != m_gridPointer;
  const bool noteChanged = note != m_hoveredAnnotation;
  m_hovered = hovered;
  m_hoveredAnnotation = note;
  m_gridPointer = gridded;
  // What the hover marks of the annotations (mitcad#5496): a drawn
  // rectangle's four sides together.
  if (noteChanged && note != 0) {
    QStringList ids;
    for (const int id : hoveredAnnotations()) {
      ids << QString::number(id);
    }
    qDebug().noquote() << QStringLiteral("Drawing annotations hovered: %1").arg(ids.join(QStringLiteral(", ")));
  }
  // A projected view's box beside its parent, a section's or a detail's
  // where it goes (mitcad#725).
  if (((m_placing && (m_pick == SheetPick::Line || m_pick == SheetPick::Circle)) ||
       (m_pick == SheetPick::OutOfView && under == 0)) &&
      !previewBox().isNull()) {
    logPreview(QStringLiteral("view box"));
  }
  // What a click would pick: the workspace asks the model (mitcad#725).
  // A section's line's or a break's second click snaps on the view of its
  // first (mitcad#1362), wherever it is.
  if (asksHover()) {
    emit hoverRequested(m_pick == SheetPick::Line && !m_picks.points.isEmpty() ? m_picks.view
                        : m_pick == SheetPick::Picks                           ? pickViewAt(at)
                                                                               : under,
                        at);
  }
  // Where a dimension placed snaps (mitcad#1173); Shift or Alt held:
  // where it is clicked (mitcad#1362).
  if (m_pick == SheetPick::Picks && m_placing) {
    emit placingMoved(at, dragsFreely(event->modifiers()));
  }
  // A new view's preview where a click puts it (mitcad#5931): the
  // workspace sees whether the tool's picks changed what it shows.
  if (m_pick == SheetPick::Point || m_pick == SheetPick::OutOfView || m_placing) {
    emit viewPlacingMoved();
  }
  // Where it lands on the grid (mitcad#5970); Shift or Alt held: where it
  // is clicked.
  logViewLanding(dragsFreely(event->modifiers()));
  // Painted again only when what shows changed (mitcad#759): the outline
  // under the pointer, or what follows it; the model's hover marks paint
  // when they come (setHoverMarks).
  if (hoverChanged || followsPointer() || m_viewPreview.has_value()) {
    update();
  }
}

void DrawingSheetView::enterEvent(QEnterEvent* event) {
  QWidget::enterEvent(event);
  // The pointer over the sheet again without a move, as when a job's
  // progress dialog closes (its showing took the pointer away, leaveEvent):
  // what a click there would pick is asked again (mitcad#753).
  if (asksHover() && m_drag == Drag::None) {
    const QPointF at = toSheet(event->position());
    emit hoverRequested(m_pick == SheetPick::Line && !m_picks.points.isEmpty() ? m_picks.view
                        : m_pick == SheetPick::Picks                           ? pickViewAt(at)
                                                                               : viewAt(at),
                        at);
  }
}

void DrawingSheetView::leaveEvent(QEvent* event) {
  QWidget::leaveEvent(event);
  if (m_draftHooks.leave) {
    m_draftHooks.leave();
  }
  if (m_draftHooks.hover) {
    m_draftHooks.hover(std::nullopt, 1.0 / m_zoom);
  }
  m_pointerIn = false;
  m_hovered = 0;
  m_hoveredAnnotation = 0;
  m_gridPointer.reset();
  if (m_pick == SheetPick::Picks || drawsOutside(m_pick) || m_pick == SheetPick::Line || asksPlaceHover() ||
      m_pick == SheetPick::EdgeThenPlace) {
    emit hoverRequested(-1, QPointF());
  }
  update();
}

void DrawingSheetView::mouseDoubleClickEvent(QMouseEvent* event) {
  if (event->button() == Qt::MiddleButton) {
    fit();
    event->accept();
    return;
  }
  if (event->button() != Qt::LeftButton || m_pick != SheetPick::None || m_blockEditor != nullptr) {
    // As a press: a tool takes its clicks as they come.
    mousePressEvent(event);
    return;
  }
  const QPointF sheetAt = toSheet(event->position());
  const int note = annotationAt(sheetAt);
  // A custom table's cell (mitcad#5430): typed in place.
  if (const SheetAnnotation* table = note != 0 ? annotation(note) : nullptr) {
    int row = 0;
    int column = 0;
    if (customTableCell(*table, sheetAt, &row, &column)) {
      if (m_selectedAnnotation != note) {
        selectAnnotation(note);
      }
      emit tableCellChosen(note, row, column);
      editTableCell(note, row, column);
      return;
    }
    // An inspection table's cell that takes a text (mitcad#6963).
    if (const QJsonObject cell = inspectionCell(*table, sheetAt); !cell.isEmpty()) {
      if (m_selectedAnnotation != note) {
        selectAnnotation(note);
      }
      editInspectionCell(note, cell);
      return;
    }
  }
  if (note != 0) {
    qDebug().noquote() << QStringLiteral("Drawing annotation %1 double-clicked").arg(note);
    emit annotationDoubleClicked(note);
    return;
  }
  mousePressEvent(event);
}

void DrawingSheetView::contextMenuEvent(QContextMenuEvent* event) {
  event->accept();
  // The title block editor has no menu: its panel has its tools.
  if (m_pick != SheetPick::None || m_blockEditor != nullptr) {
    return; // a tool's clicks; the right one is its Esc (mouseReleaseEvent)
  }
  // The right click that ended a tool opens no menu (mitcad#1404): where
  // the menu comes after the release (Windows), the tool is gone by then.
  if (event->reason() == QContextMenuEvent::Mouse && m_rightPressTool) {
    return;
  }
  const QPointF at = toSheet(QPointF(event->pos()));
  const int note = annotationAt(at);
  // A drafting entity of the paper space (mitcad#7453): its menu, not that
  // of the view it lies on.
  if (note == 0 && m_draftHooks.menu && m_draftHooks.menu(at, 1.0 / m_zoom)) {
    m_menuLetter = -1;
    emit contextMenuRequested(at, event->globalPos());
    return;
  }
  int under = note == 0 ? viewAt(at) : 0;
  // A view's label is its view's (mitcad#1909: Reset Label Position).
  if (note == 0 && under == 0) {
    under = labelAt(at);
  }
  // A section's letter is its section view's (mitcad#3466: Reset Label
  // Position for that letter), over the parent it stands on.
  m_menuLetter = -1;
  if (note == 0) {
    int end = 0;
    const int lettered = letterAt(at, &end);
    if (lettered != 0) {
      under = lettered;
      m_menuLetter = end;
    }
  }
  // The menu is for what is under the pointer: selected first, unless it is
  // one of several selected (the menu is then theirs).
  if (note != 0 && !isSelectedAnnotation(note)) {
    selectAnnotation(note);
  } else if (note == 0 && under != 0 && !isSelectedView(under)) {
    selectAnnotation(0);
    selectView(under);
  } else if (note == 0 && under == 0) {
    clearSelection();
  }
  emit contextMenuRequested(at, event->globalPos());
}

void DrawingSheetView::mouseReleaseEvent(QMouseEvent* event) {
  if (event->button() == Qt::RightButton) {
    // A right click while a tool picks is the tool's Esc, without a menu
    // (mitcad#1404, as a sketch's, mitcad#1085): the picks so far (a
    // line's first end, an annotation's picks, the placing click), else
    // the tool. A right drag is not a click. A middle pan or a left drag
    // under way goes on. Where the tool has a menu of its own there (the
    // Dimension tool over a circle or an arc, mitcad#4285), that menu. A
    // drafting command's Esc too (mitcad#7453).
    if (m_rightPressTool && (m_pick != SheetPick::None || draftRuns())) {
      const QPointF moved = event->position() - m_rightPressAt;
      if (std::hypot(moved.x(), moved.y()) <= kRightClickPixels) {
        const QPointF at = toSheet(event->position());
        if (m_pick != SheetPick::None && m_toolMenu &&
            m_toolMenu(viewAt(at), at, event->globalPosition().toPoint())) {
          qDebug().noquote() << QStringLiteral("Drawing right-click: the tool's menu");
        } else if (m_pick == SheetPick::None) {
          qDebug().noquote() << QStringLiteral("Drawing right-click: Esc of the drafting command");
          emit toolCancelled();
        } else {
          qDebug().noquote() << QStringLiteral("Drawing right-click: Esc of the tool");
          emit toolCancelled();
        }
      } else {
        qDebug().noquote() << QStringLiteral("Drawing right drag: not a click");
      }
    }
    return;
  }
  if (event->button() == Qt::LeftButton) {
    disarmHold();
    // The release of a drafting snap's click (mitcad#4738).
    if (m_draftPressed) {
      m_draftPressed = false;
      return;
    }
    if (m_holdTaken) {
      // The release of the press that opened the pick list (mitcad#3190):
      // no click; the list stays open for a row's.
      m_holdTaken = false;
      m_drag = Drag::None;
      return;
    }
  }
  // The release of a drag Esc ended (mitcad#4659): nothing moves, nothing
  // is picked.
  if (m_dragCancelled && event->button() == Qt::LeftButton) {
    m_dragCancelled = false;
    m_drag = Drag::None;
    update();
    return;
  }
  const QPointF at = toSheet(event->position());
  // Shift or Alt with the click or at the drag's end: placed freely
  // (mitcad#1173, mitcad#1362).
  m_releaseModifiers = event->modifiers();
  m_dragSnapped = false;
  m_viewDragSnapped = false;
  m_snapHint.clear();
  const Drag drag = m_drag;
  // A section's line's corner, leg or arrow dragged (mitcad#3954): what the
  // drag leaves, worked out before it ends, as Shift or Alt at the release
  // say (mitcad#6124).
  if (draggingCutLine() && m_dragMoved) {
    dragCutTo(at, dragsFreely(m_releaseModifiers));
  }
  const bool cutGridded = m_cutGridded;
  m_cutGridded = false;
  m_cutSnapped = false;
  const QVector<QPointF> edited =
      drag == Drag::CutCorner || drag == Drag::CutLeg ? editedCorners() : QVector<QPointF>();
  // A viewing arrow on the grid's steps (mitcad#5970), as Shift or Alt at
  // the release say.
  if (drag == Drag::Arrow) {
    m_arrowSnapBy = arrowSnap(dragsFreely(m_releaseModifiers));
    m_arrowSnapped = m_arrowSnapBy.has_value();
  }
  const double arrowBy = drag == Drag::Arrow ? arrowMove() : 0.0;
  const double depthBy = drag == Drag::Depth ? depthMove() : 0.0;
  m_arrowSnapBy.reset();
  // A drawn item's end, grip or rectangle corner dropped (mitcad#5357): its
  // place worked out while the drag still lasts, so that the grid's snap
  // (which asks draggingSketchEnd()) takes it as during the move.
  double sketchAngle = -1.0;
  const QPointF sketchTo =
      drag == Drag::SketchEnd && m_dragMoved
          ? sketchEndTarget(at, dragsFreely(m_releaseModifiers), m_dragCorner ? nullptr : &sketchAngle)
          : at;
  m_drag = Drag::None;
  if (drag == Drag::Pan) {
    // A middle click, not a drag (mitcad#5674): its step's, when it has
    // one (Auto Re-attach waiting for a second pick).
    if (event->button() == Qt::MiddleButton && m_middleClick) {
      const QPointF moved = event->position() - m_middlePressAt;
      if (std::hypot(moved.x(), moved.y()) <= kRightClickPixels && m_middleClick()) {
        qDebug().noquote() << QStringLiteral("Drawing middle click: taken");
        settleLater();
        return;
      }
    }
    logPlaces();
    // The sheet's picture painted again where the pan left it
    // (mitcad#3390).
    settleLater();
    return;
  }
  if (event->button() != Qt::LeftButton) {
    return;
  }
  // A move of the title block editor ends (mitcad#1625).
  if (m_blockEditor != nullptr) {
    const QString what = m_blockEditor->release(at);
    if (!what.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Title block %1").arg(what);
      emit titleBlockEdited();
    }
    update();
    return;
  }
  // A drafting entity or a grip let go (mitcad#7453).
  if (drag == Drag::Draft) {
    const bool moved = std::exchange(m_dragMoved, false);
    if (m_draftHooks.drop) {
      m_draftHooks.drop(at, 1.0 / m_zoom, m_releaseModifiers, moved);
    }
    update();
    return;
  }
  // Several selected items dragged together; a click on one of them
  // without a drag selects it alone (mitcad#725).
  // A Shift click on an item (mitcad#3893): into the selection or out of
  // it; a Shift drag moves as a drag without Shift does.
  const bool shiftToggle = m_shiftToggle && (drag == Drag::View || drag == Drag::Annotation);
  m_shiftToggle = false;
  if (shiftToggle && !m_dragMoved) {
    m_dragSelection = false;
    m_dragTip = false;
    toggleSelected(drag == Drag::View ? m_dragView : 0, drag == Drag::Annotation ? m_dragView : 0);
    update();
    return;
  }
  if ((drag == Drag::View || drag == Drag::Annotation) && m_dragSelection) {
    m_dragSelection = false;
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing selection dragged by %1,%2")
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit selectionMoved(m_dragOffset, drag == Drag::View ? m_dragView : 0, drag == Drag::Annotation ? m_dragView : 0);
    } else if (drag == Drag::View) {
      selectView(m_dragView);
    } else {
      selectAnnotation(m_dragView);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::View) {
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 dragged by %2,%3")
                                .arg(m_dragView)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit viewMoved(m_dragView, m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::Label) {
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 label dragged by %2,%3")
                                .arg(m_dragView)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit viewLabelMoved(m_dragView, m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::Letter) {
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 letter %2 dragged by %3,%4")
                                .arg(m_dragView)
                                .arg(m_dragLetter)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit sectionLetterMoved(m_dragView, m_dragLetter, m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::Depth) {
    // A section's depth line (mitcad#6983): the depth reaches where its
    // middle was dropped.
    const SheetView* cut = view(m_dragView);
    if (m_dragMoved && cut != nullptr && m_dragHandle >= 0 && m_dragHandle < cut->depthLines.size()) {
      const SheetView::DepthLine depth = cut->depthLines[m_dragHandle];
      const QPointF to = depth.line.center() + depth.behind * depthBy;
      qDebug().noquote() << QStringLiteral("Drawing view %1 depth line %2 dragged to %3,%4%5")
                                .arg(m_dragView)
                                .arg(m_dragHandle)
                                .arg(to.x(), 0, 'f', 1)
                                .arg(to.y(), 0, 'f', 1)
                                .arg(cutGridded ? QStringLiteral(": on the %1 mm grid").arg(m_gridStep, 0, 'f', 2)
                                                : QString());
      emit sectionDepthDragged(m_dragView, depth.leg, to);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::CutCorner || drag == Drag::CutLeg || drag == Drag::Arrow) {
    if (m_dragMoved && drag == Drag::Arrow && m_arrowSnapped && std::abs(arrowBy) < 1e-9) {
      // Less than half a grid step (mitcad#5970): it stays.
      qDebug().noquote() << QStringLiteral("Drawing view %1 arrow %2 stays: dragged less than half a grid step")
                                .arg(m_dragView)
                                .arg(m_dragHandle);
    } else if (m_dragMoved && drag == Drag::Arrow) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 arrow %2 dragged by %3")
                                .arg(m_dragView)
                                .arg(m_dragHandle)
                                .arg(arrowBy, 0, 'f', 1);
      emit sectionArrowMoved(m_dragView, m_dragHandle, arrowBy);
    } else if (m_dragMoved && edited.size() >= 2) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 section line %2 %3 dragged to %4,%5%6")
                                .arg(m_dragView)
                                .arg(drag == Drag::CutLeg ? QStringLiteral("leg") : QStringLiteral("corner"))
                                .arg(m_dragHandle)
                                .arg(m_dragTo.x(), 0, 'f', 1)
                                .arg(m_dragTo.y(), 0, 'f', 1)
                                .arg(cutGridded ? QStringLiteral(": on the %1 mm grid").arg(m_gridStep, 0, 'f', 2)
                                                : QString());
      emit sectionLineEdited(m_dragView, edited);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::SketchEnd) {
    // A drawn line's or arc's end handle (mitcad#5003): where it went,
    // snapped as it showed (Shift or Alt at the release: where dropped).
    if (m_dragMoved && m_dragCorner) {
      // A drawn rectangle's corner (mitcad#5357).
      m_dragTo = sketchTo;
      qDebug().noquote() << QStringLiteral("Drawing rectangle %1 corner %2 dragged to %3,%4")
                                .arg(m_dragView)
                                .arg(m_dragHandle)
                                .arg(m_dragTo.x(), 0, 'f', 1)
                                .arg(m_dragTo.y(), 0, 'f', 1);
      emit rectangleCornerDragged(m_dragView, m_dragHandle, m_dragTo);
    } else if (m_dragMoved) {
      const double angle = sketchAngle;
      m_dragTo = sketchTo;
      qDebug().noquote() << QStringLiteral("Drawing annotation %1 end %2 dragged to %3,%4%5")
                                .arg(m_dragView)
                                .arg(m_dragHandle)
                                .arg(m_dragTo.x(), 0, 'f', 1)
                                .arg(m_dragTo.y(), 0, 'f', 1)
                                .arg(angle >= 0.0 ? QStringLiteral(" (at %1 degrees)").arg(angle, 0, 'f', 0)
                                                  : QString());
      emit sketchEndDragged(m_dragView, m_dragHandle, m_dragTo);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::DetailCircle) {
    QPointF center;
    double radius = 0.0;
    if (m_dragMoved && detailCircle(m_dragView, &center, &radius)) {
      qDebug().noquote() << QStringLiteral("Drawing detail %1 circle dragged by %2,%3")
                                .arg(m_dragView)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit detailCircleMoved(m_dragView, center + m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::TableColumn) {
    // A table's column's right border dragged (mitcad#4704): its width,
    // one step; the model refuses one too narrow for its text.
    if (m_dragMoved) {
      const double width = m_dragBorder.right + m_dragOffset.x() - m_dragBorder.left;
      qDebug().noquote() << QStringLiteral("Drawing table %1 column %2 dragged to %3 mm")
                                .arg(m_dragView)
                                .arg(m_tableColumn)
                                .arg(width, 0, 'f', 1);
      if (width > 0.0) {
        emit tableColumnResized(m_dragView, m_tableColumn, width);
      }
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::NoteEdge) {
    // A note's text's outer edge dragged (mitcad#8119): its width, one step.
    if (m_dragMoved) {
      const double by = m_dragRight ? m_dragOffset.x() : -m_dragOffset.x();
      const double width = m_dragBorder.right - m_dragBorder.left + by;
      qDebug().noquote() << QStringLiteral("Drawing note %1 dragged to %2 mm").arg(m_dragView).arg(width, 0, 'f', 1);
      emit noteWidthDragged(m_dragView, width);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::PageFrame) {
    // The frame of a page of the Notebook dragged (mitcad#8137): its size,
    // one step.
    if (m_dragMoved) {
      const QSizeF size = draggedFrame().size();
      qDebug().noquote() << QStringLiteral("Drawing page %1 frame dragged to %2 x %3 mm")
                                .arg(m_dragView)
                                .arg(size.width(), 0, 'f', 1)
                                .arg(size.height(), 0, 'f', 1);
      emit pageFrameDragged(m_dragView, size);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::TableRow) {
    // A custom table's row's lower border dragged (mitcad#5430): its
    // height, one step; the model refuses one that is no length.
    if (m_dragMoved) {
      const double height = m_dragBorder.top - (m_dragBorder.bottom + m_dragOffset.y());
      qDebug().noquote() << QStringLiteral("Drawing table %1 row %2 dragged to %3 mm")
                                .arg(m_dragView)
                                .arg(m_tableRow + 1)
                                .arg(height, 0, 'f', 1);
      if (height > 0.0) {
        emit tableRowResized(m_dragView, m_tableRow, height);
      }
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::Annotation && m_dragTip) {
    // A datum's triangle or a frame's arrow: its tip slides along its
    // edge, the square or the frame following (mitcad#1295); a note's or a
    // balloon's arrowhead slides alone, its text or circle staying
    // (mitcad#3186).
    m_dragTip = false;
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing annotation %1 tip dragged by %2,%3")
                                .arg(m_dragView)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit annotationTipMoved(m_dragView, m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  if (drag == Drag::Annotation) {
    if (m_dragMoved) {
      qDebug().noquote() << QStringLiteral("Drawing annotation %1 dragged by %2,%3")
                                .arg(m_dragView)
                                .arg(m_dragOffset.x(), 0, 'f', 1)
                                .arg(m_dragOffset.y(), 0, 'f', 1);
      emit annotationMoved(m_dragView, m_dragOffset);
    }
    m_dragMoved = false;
    update();
    return;
  }
  // A box selection (mitcad#3651); a click without a drag selected
  // nothing on the press already.
  if (drag == Drag::Box) {
    if (m_dragMoved) {
      finishBox(at);
    }
    m_dragMoved = false;
    m_boxAdds = false;
    update();
    return;
  }
  const int under = viewAt(at);
  if (m_placing) {
    // The click that places the view of the line or circle drawn.
    ToolPicks picks = m_picks;
    picks.points.append(at);
    resetPicks();
    emit picked(picks);
    m_dragMoved = false;
    update();
    return;
  }
  switch (m_pick) {
  case SheetPick::None:
    break;
  case SheetPick::Point:
    emit picked(ToolPicks{under, {at}, 0.0, {}, {}, {}, {}});
    break;
  case SheetPick::OutOfView:
    if (drag == Drag::OutOfView) {
      const SheetView* from = view(m_dragView);
      const bool outside = from != nullptr && !from->box.adjusted(-2.0, -2.0, 2.0, 2.0).contains(at);
      if (m_dragMoved && outside) {
        // Dragged out of the view: one projected from it, there.
        m_parentView = m_dragView;
        emit picked(ToolPicks{m_dragView, {at}, 0.0, {}, {}, {}, {}});
      } else {
        // A click on a view: the next views are projected from it.
        setParentView(m_dragView);
        qDebug().noquote() << QStringLiteral("Drawing projected views from view %1").arg(m_dragView);
      }
    } else if (m_parentView != 0 && under == 0) {
      emit picked(ToolPicks{m_parentView, {at}, 0.0, {}, {}, {}, {}});
    }
    break;
  case SheetPick::Line: {
    const bool first = m_picks.points.isEmpty();
    if (first && under == 0) {
      break; // on a view only
    }
    // Each click snaps as a line's do, on the view of the first
    // (mitcad#1362); a section's second, near nothing, to a multiple of 45
    // degrees from its first; Shift (or Alt): where it is clicked.
    const int on = first ? under : m_picks.view;
    const bool freely = dragsFreely(m_releaseModifiers);
    std::optional<QPointF> snap;
    // A break's side on the sheet's grid before the model's points
    // (mitcad#4635); a section's line's point near none of them, turned or
    // not (mitcad#6124).
    bool gridded = false;
    if (!freely && m_gridSnap) {
      snap = m_gridSnap(on, at);
      gridded = snap.has_value();
    }
    if (!snap && !freely && m_pointSnap) {
      snap = m_pointSnap(on, at);
    }
    double angle = -1.0;
    QPointF point = lineEnd(at, snap, freely, &angle);
    if (angle >= 0.0) {
      qDebug().noquote() << QStringLiteral("Drawing snap: section line at %1 degrees").arg(angle, 0, 'f', 0);
    }
    if (!snap && !freely) {
      if (const std::optional<QPointF> to = sectionGridClick(at)) {
        point = *to;
        gridded = true;
      }
    }
    // An offset or an angled section's line (mitcad#3954, mitcad#6983): a
    // click on its last corner again ends it, also where the grid would put
    // it elsewhere.
    const bool ends = m_lineCorners <= 0 && m_picks.points.size() >= 3 &&
                      (distance(toWidget(m_picks.points.last()), toWidget(point)) <= kPolygonClose ||
                       (gridded && distance(toWidget(m_picks.points.last()), toWidget(at)) <= kPolygonClose));
    // A next click the tool turns down (mitcad#4635: a break's two sides
    // at one place; mitcad#6124: a section's line's two points at one): the
    // pick waits for another.
    if (!first && !ends && m_pickRefused && m_pickRefused(m_picks, point)) {
      qDebug().noquote() << QStringLiteral("Drawing point %1 at %2,%3 turned down: the same place")
                                .arg(m_picks.points.size() + 1)
                                .arg(point.x(), 0, 'f', 1)
                                .arg(point.y(), 0, 'f', 1);
      update();
      break;
    }
    if (first) {
      m_picks.view = under;
      // The straight edge a section's line starts on (mitcad#6983).
      m_edgeDirection.reset();
      if (m_place && m_edgeDirectionAt) {
        m_edgeDirectionAt(under, at);
      }
    }
    if (ends) {
      qDebug().noquote() << QStringLiteral("Drawing line ended: %1 corners on view %2")
                                .arg(m_picks.points.size())
                                .arg(m_picks.view);
    } else {
      m_picks.points.append(point);
      m_hoverMarks = QJsonArray();
      qDebug().noquote() << QStringLiteral("Drawing point %1 at %2,%3%4")
                                .arg(m_picks.points.size())
                                .arg(point.x(), 0, 'f', 1)
                                .arg(point.y(), 0, 'f', 1)
                                .arg(gridded ? QStringLiteral(" (on the grid)")
                                     : snap  ? QStringLiteral(" (snapped)")
                                     : angle >= 0.0
                                         ? QStringLiteral(" (at %1 degrees)").arg(angle, 0, 'f', 0)
                                         : QString());
    }
    // Two clicks, or an offset or an angled section's (mitcad#3954) until
    // it ends.
    const bool done = ends || (m_lineCorners > 0 && m_picks.points.size() >= std::max(2, m_lineCorners));
    if (done) {
      if (m_place) {
        startPlacing();
        break;
      }
      const ToolPicks picks = m_picks;
      resetPicks();
      emit picked(picks);
    }
    break;
  }
  case SheetPick::Circle: {
    // Its middle and its edge on the sheet's grid (mitcad#4635: a detail's
    // circle); Shift or Alt: where clicked.
    const std::optional<QPointF> gridded = gridClick(at, dragsFreely(m_releaseModifiers));
    const QPointF point = gridded.value_or(at);
    if (m_picks.points.isEmpty()) {
      if (under == 0) {
        break;
      }
      m_picks.view = under;
      m_picks.points.append(point);
      if (gridded) {
        qDebug().noquote() << QStringLiteral("Drawing circle middle at %1,%2 (on the grid)")
                                  .arg(point.x(), 0, 'f', 1)
                                  .arg(point.y(), 0, 'f', 1);
      }
    } else {
      // An edge the tool turns down (on its middle): another click.
      if (m_pickRefused && m_pickRefused(m_picks, point)) {
        qDebug().noquote() << QStringLiteral("Drawing circle edge at %1,%2 turned down: on its middle")
                                  .arg(point.x(), 0, 'f', 1)
                                  .arg(point.y(), 0, 'f', 1);
        update();
        break;
      }
      const double radius = distance(m_picks.points.first(), point);
      if (!(radius > 0.0)) {
        break;
      }
      if (gridded) {
        qDebug().noquote() << QStringLiteral("Drawing circle radius %1 (on the grid)").arg(radius, 0, 'f', 2);
      }
      m_picks.radius = radius;
      if (m_place) {
        startPlacing();
        break;
      }
      const ToolPicks picks = m_picks;
      resetPicks();
      emit picked(picks);
    }
    break;
  }
  case SheetPick::Picks:
    // The workspace asks the model what the click picks; beside every
    // view, on an Edge Extension's or a drawn Line's view (mitcad#4500).
    emit pickRequested(pickViewAt(at), at);
    break;
  case SheetPick::Annotation: {
    // The annotation clicked, none beside every one (the workspace says so;
    // mitcad#6963).
    const int id = annotationAt(at);
    emit picked(ToolPicks{under, {at}, 0.0, {}, id != 0 ? QJsonArray{id} : QJsonArray(), {}, {}});
    break;
  }
  case SheetPick::InspectionItem: {
    const int item = inspectionItemAt(at);
    emit picked(ToolPicks{under, {at}, 0.0, {}, item != 0 ? QJsonArray{item} : QJsonArray(), {}, {}});
    break;
  }
  case SheetPick::EdgeThenPlace: {
    // A straight edge of a view (an auxiliary view's, mitcad#5184), then
    // where the view goes; a click on no straight edge waits for another
    // (the workspace says so).
    if (under == 0 || !m_edgeLine) {
      break;
    }
    const std::optional<QLineF> edge = m_edgeLine(under, at);
    if (!edge) {
      break;
    }
    m_picks.view = under;
    m_picks.points.append(at);
    m_auxEdge = *edge;
    // The edge picked is drawn from now on, not its hover mark
    // (mitcad#5970).
    m_hoverMarks = QJsonArray();
    qDebug().noquote() << QStringLiteral("Drawing picked edge on view %1").arg(under);
    startPlacing();
    break;
  }
  case SheetPick::ViewThenPlace:
    // The view (a table's), then where it goes.
    if (under == 0) {
      break;
    }
    m_picks.view = under;
    m_picks.points.append(at);
    qDebug().noquote() << QStringLiteral("Drawing picked view %1").arg(under);
    startPlacing();
    break;
  case SheetPick::Segment:
  case SheetPick::ArcPoints:
  case SheetPick::CirclePoints:
  case SheetPick::Corners: {
    // Anywhere on the sheet (mitcad#729): the view under the first click
    // is the one it may be drawn in. A circle and a rectangle (mitcad#4685)
    // take two clicks, as a line does.
    if (m_picks.points.isEmpty()) {
      m_picks.view = under;
    }
    // On a view it snaps to an edge's end or middle or a centre near it
    // (mitcad#1272), anywhere to what is drawn on the sheet near it, its
    // ends, middles, centres, quadrants and crossings (mitcad#5553; the
    // workspace asks for both, the nearer taken); Shift, or Alt
    // (mitcad#1362): where it is clicked.
    QPointF point = at;
    bool snapped = false;
    if (m_pointSnap && !dragsFreely(m_releaseModifiers)) {
      if (const std::optional<QPointF> to = m_pointSnap(under, at)) {
        point = *to;
        snapped = true;
      }
    }
    // Near no such point, on the grid of the view it is drawn in or of the
    // sheet (mitcad#4635).
    bool gridded = false;
    if (!snapped) {
      if (const std::optional<QPointF> to = gridClick(at, dragsFreely(m_releaseModifiers))) {
        point = *to;
        gridded = true;
      }
    }
    // Line's second end drawn in a view near no such point and off the
    // grid (mitcad#5003): turned onto an angle from its first.
    double angle = -1.0;
    if (!snapped && !gridded && m_pick == SheetPick::Segment) {
      point = lineEnd(at, std::nullopt, dragsFreely(m_releaseModifiers), &angle);
    }
    m_picks.points.append(point);
    m_hoverMarks = QJsonArray();
    qDebug().noquote() << QStringLiteral("Drawing point %1 at %2,%3%4")
                              .arg(m_picks.points.size())
                              .arg(point.x(), 0, 'f', 1)
                              .arg(point.y(), 0, 'f', 1)
                              .arg(snapped        ? QStringLiteral(" (snapped)")
                                   : gridded      ? QStringLiteral(" (on the grid)")
                                   : angle >= 0.0 ? QStringLiteral(" (at %1 degrees)").arg(angle, 0, 'f', 0)
                                                  : QString());
    const qsizetype needed = m_pick == SheetPick::ArcPoints ? 3 : 2;
    if (m_picks.points.size() >= needed) {
      const ToolPicks picks = m_picks;
      resetPicks();
      emit picked(picks);
    }
    break;
  }
  case SheetPick::Polygon: {
    // A local section's boundary (mitcad#3519): its first corner on a
    // view, the others anywhere; a click on the first corner again closes
    // it, one on the last corner again adds none.
    if (m_picks.points.isEmpty()) {
      if (under == 0) {
        break; // on a view only
      }
      m_picks.view = under;
    } else if (m_picks.points.size() >= 3 &&
               distance(toWidget(m_picks.points.first()), toWidget(at)) <= kPolygonClose) {
      const ToolPicks picks = m_picks;
      resetPicks();
      qDebug().noquote() << QStringLiteral("Drawing boundary closed: %1 corners on view %2")
                                .arg(picks.points.size())
                                .arg(picks.view);
      emit picked(picks);
      break;
    } else if (distance(toWidget(m_picks.points.last()), toWidget(at)) < 1.0) {
      break;
    }
    m_picks.points.append(at);
    qDebug().noquote() << QStringLiteral("Drawing corner %1 at %2,%3")
                              .arg(m_picks.points.size())
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    break;
  }
  }
  m_dragMoved = false;
  update();
}

void DrawingSheetView::wheelEvent(QWheelEvent* event) {
  const double steps = event->angleDelta().y() / 120.0;
  if (steps == 0.0) {
    return;
  }
  // A wheel during a 3D mouse motion on the sheet, or just after it, is
  // taken for the vendor driver's emulated input and ignored, as in the 3D
  // view (mitcad#1981, mitcad#3132): it would zoom against the motion.
  const std::int64_t now = spaceMouseNow();
  if (!m_spaceMouseWheel.allowWheel(now)) {
    event->accept();
    int skipped = 0;
    if (m_spaceMouseWheel.logIgnored(now, skipped)) {
      qDebug().noquote() << QStringLiteral("3D mouse: wheel ignored on the sheet during a motion%1")
                                .arg(skipped > 0 ? QStringLiteral(", %1 more not logged").arg(skipped) : QString());
    }
    return;
  }
  // Reverse the zoom direction flips it as in the 3D view (mitcad#5407).
  const bool reversed = m_reverseZoom ? m_reverseZoom() : false;
  if (m_loggedReverseZoom != reversed) {
    m_loggedReverseZoom = reversed;
    qDebug().noquote() << QStringLiteral("Drawing sheet: wheel zoom reversed %1")
                              .arg(reversed ? QStringLiteral("on") : QStringLiteral("off"));
  }
  // About the point under the pointer.
  const QPointF under = toSheet(event->position());
  m_zoom = std::clamp(m_zoom * std::pow(1.15, reversed ? -steps : steps), 0.05, 200.0);
  m_origin = QPointF(event->position().x() - under.x() * m_zoom, event->position().y() + under.y() * m_zoom);
  m_fitted = false;
  logPlaces();
  sheetMotion();
}

bool DrawingSheetView::event(QEvent* event) {
  // The sheet's keys before the window's shortcuts (Delete, Esc, Home),
  // without modifiers only: Ctrl+Backspace and the like stay the window's.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const int k = key->key();
    if (unmodified(key) &&
        (k == Qt::Key_Delete || k == Qt::Key_Backspace || k == Qt::Key_Escape || k == Qt::Key_Home)) {
      event->accept();
      return true;
    }
    // Enter while a drafting command runs is its (mitcad#7453).
    if (unmodified(key) && (k == Qt::Key_Return || k == Qt::Key_Enter) && draftRuns()) {
      event->accept();
      return true;
    }
    // So is what is typed then, whatever shortcut shares the letter
    // (mitcad#7747).
    if (typedForDraft(key)) {
      event->accept();
      return true;
    }
    // Copy and Paste of drawing items (mitcad#3651) with no tool on.
    if (m_pick == SheetPick::None && m_blockEditor == nullptr &&
        (key->matches(QKeySequence::Copy) || key->matches(QKeySequence::Paste))) {
      event->accept();
      return true;
    }
  }
  return QWidget::event(event);
}

bool DrawingSheetView::typedForDraft(const QKeyEvent* key) const {
  // AltGr's characters too: the @ of a relative point on many keyboards.
  if (!isDraftTypedKey(key->modifiers(), key->text()) &&
      !typesWithAltGr(key->modifiers(), key->text(), currentTypingPlatform())) {
    return false;
  }
  if (m_draftKeyTarget == nullptr || !m_draftKeyTarget->isVisible() || !draftRuns()) {
    return false;
  }
  // A field open over the sheet keeps the keyboard, also for a key it left.
  const QWidget* focus = window()->focusWidget();
  return focus == nullptr || focus == this || !isAncestorOf(focus);
}

bool DrawingSheetView::cancelPicks() {
  if (m_picks.points.isEmpty() && !m_placing && m_pickMarks.isEmpty()) {
    return false;
  }
  resetPicks();
  update();
  return true;
}

bool DrawingSheetView::ownHandleAt(const QPointF& sheet) const {
  TableBorder border;
  int index = 0;
  bool outer = true;
  bool lower = false;
  return tableBorderAt(sheet, &border) || noteEdgeAt(sheet, &border, &outer) || pageFrameAt(sheet, &outer, &lower) || tableRowBorderAt(sheet, &border) || sketchEndAt(sheet) >= 0 ||
         rectangleCornerAt(sheet) >= 0 || cutHandleAt(sheet, &index) != Drag::None;
}

void DrawingSheetView::askDraftSnap(Qt::KeyboardModifiers modifiers) {
  if (m_drag == Drag::Draft) {
    if (m_dragMoved && m_draftHooks.drag) {
      m_draftHooks.drag(m_pointer, 1.0 / m_zoom, modifiers);
    }
  } else if (m_drag == Drag::None && m_pick == SheetPick::None && m_pointerIn && draftRuns() && m_draftHooks.move) {
    m_draftHooks.move(m_pointer, 1.0 / m_zoom, modifiers);
  }
}

void DrawingSheetView::keyReleaseEvent(QKeyEvent* event) {
  // Alt or Shift let go: a dimension placed or dragged snaps again
  // (mitcad#1173, mitcad#1294; Shift for a placing click too since
  // mitcad#1362), a section's line follows its snap again.
  if ((event->key() == Qt::Key_Alt || event->key() == Qt::Key_Shift) && !event->isAutoRepeat()) {
    Qt::KeyboardModifiers held = event->modifiers();
    held.setFlag(event->key() == Qt::Key_Alt ? Qt::AltModifier : Qt::ShiftModifier, false);
    askDraftSnap(held);
    askSnap(false);
    if (followsPointer()) {
      update();
    }
  }
  QWidget::keyReleaseEvent(event);
}

void DrawingSheetView::keyPressEvent(QKeyEvent* event) {
  // Alt or Shift held: a dimension placed or dragged goes where the
  // pointer is (mitcad#1173, mitcad#1294, mitcad#1362), a section's line
  // runs to the pointer.
  if ((event->key() == Qt::Key_Alt || event->key() == Qt::Key_Shift) && !event->isAutoRepeat()) {
    Qt::KeyboardModifiers held = event->modifiers();
    held.setFlag(event->key() == Qt::Key_Alt ? Qt::AltModifier : Qt::ShiftModifier, true);
    askDraftSnap(held);
    askSnap(true);
    if (followsPointer()) {
      update();
    }
  }
  // Copy and Paste of drawing items (mitcad#3651): the workspace copies
  // the selection and pastes, at the pointer when it is on the sheet.
  if (m_pick == SheetPick::None && m_blockEditor == nullptr) {
    if (event->matches(QKeySequence::Copy)) {
      emit copyRequested();
      return;
    }
    if (event->matches(QKeySequence::Paste)) {
      emit pasteRequested(m_pointer, m_pointerIn);
      return;
    }
  }
  // What is typed while a drafting command runs is the command line's, which
  // takes the keys (mitcad#7747: Text's height, rotation and text after the
  // click of its start point went nowhere).
  if (typedForDraft(event)) {
    // The Shift or Alt of the character was no free drag: the sheet does not
    // get its release, so the point snaps again now.
    if (dragsFreely(event->modifiers())) {
      askDraftSnap(Qt::NoModifier);
    }
    m_draftKeyTarget->setFocus(Qt::OtherFocusReason);
    QCoreApplication::sendEvent(m_draftKeyTarget, event);
    return;
  }
  if (!unmodified(event)) {
    QWidget::keyPressEvent(event);
    return;
  }
  // Enter answers the running drafting command (mitcad#7453: it ends Add
  // Symbol), as on the command line.
  if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) && draftRuns() && m_draftHooks.key &&
      m_draftHooks.key(event)) {
    return;
  }
  switch (event->key()) {
  case Qt::Key_Delete:
  case Qt::Key_Backspace:
    if (m_blockEditor != nullptr) {
      const QString gone = m_blockEditor->deleteSelected();
      if (!gone.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Title block %1 deleted").arg(gone);
        emit titleBlockEdited();
        update();
      }
      return;
    }
    // The paper space's drafting selection (mitcad#7453).
    if (selectionSize() == 0 && m_pick == SheetPick::None && m_draftHooks.erase && m_draftHooks.erase()) {
      return;
    }
    if (selectionSize() > 1 && m_pick == SheetPick::None) {
      emit deleteSelectionRequested();
      return;
    }
    if (m_selectedAnnotation != 0 && m_pick == SheetPick::None) {
      emit annotationDeleteRequested(m_selectedAnnotation);
      return;
    }
    if (m_selected != 0 && m_pick == SheetPick::None) {
      emit deleteRequested(m_selected);
      return;
    }
    break;
  case Qt::Key_Escape:
    // A drag under way ends where it began (mitcad#4659), the selection
    // as it is.
    if (cancelDrag()) {
      return;
    }
    // The workspace says what goes: the picks so far, the tool, the
    // selection or the drawing.
    emit toolCancelled();
    return;
  case Qt::Key_Home:
    fit();
    return;
  default:
    break;
  }
  QWidget::keyPressEvent(event);
}

void DrawingSheetView::setSpaceMouseRates(const SpaceMouseRates& rates, SpaceMouseMode mode) {
  // The pan and the zoom only: the sheet does not turn. A hidden sheet
  // keeps still.
  SpaceMouseRates next;
  if (isVisible()) {
    next.panX = rates.panX;
    next.panY = rates.panY;
    next.zoom = rates.zoom;
  }
  const bool wasMoving = m_spaceMouse.moving();
  m_spaceMouse = next;
  m_spaceMouseMode = mode;
  if (!next.moving()) {
    if (wasMoving) {
      endSpaceMouse();
    }
    return;
  }
  if (!wasMoving) {
    m_spaceMouseClock.invalidate();
    m_spaceMousePacer.reset();
    m_spaceMouseFrames = 0;
    m_spaceMousePanned = 0.0;
    m_spaceMouseStartZoom = m_zoom;
  }
  if (m_spaceMouseTimer == nullptr) {
    // A frame about every display refresh; each one moves the sheet by the
    // mean of the last frames' times, so that frames that come unevenly
    // move it by even amounts (SpaceMouseFramePacer, mitcad#1023).
    m_spaceMouseTimer = new QTimer(this);
    m_spaceMouseTimer->setTimerType(Qt::PreciseTimer);
    m_spaceMouseTimer->setInterval(16);
    connect(m_spaceMouseTimer, &QTimer::timeout, this, [this] {
      double interval = -1.0;
      if (m_spaceMouseClock.isValid()) {
        interval = std::max(static_cast<double>(m_spaceMouseClock.nsecsElapsed()) / 1.0e9, 0.0);
      }
      m_spaceMouseClock.start();
      stepSpaceMouse(m_spaceMousePacer.step(interval));
    });
  }
  if (!m_spaceMouseTimer->isActive()) {
    m_spaceMouseTimer->start();
  }
}

void DrawingSheetView::stepSpaceMouse(double seconds) {
  if (!m_spaceMouse.moving()) {
    return;
  }
  // About the middle of what the sheet shows: beside what covers it, as
  // fit() takes it, unless that leaves too little.
  QRect room = rect().marginsRemoved(m_fitMargins);
  if (room.width() < width() / 2 || room.height() < height() / 2) {
    room = rect();
  }
  const QPointF centre(room.left() + room.width() / 2.0, room.top() + room.height() / 2.0);
  // The zoom kept within the wheel's limits.
  const SpaceMouseSheetPlace moved =
      spaceMouseSheetStep({m_zoom, m_origin}, centre, std::max(1, height()), m_spaceMouse, seconds,
                          m_spaceMouseMode, 0.05, 200.0);
  ++m_spaceMouseFrames;
  m_spaceMousePanned += std::hypot(m_spaceMouse.panX, m_spaceMouse.panY) * std::max(seconds, 0.0);
  if (moved.zoom == m_zoom && moved.origin == m_origin) {
    return;
  }
  m_zoom = moved.zoom;
  m_origin = moved.origin;
  m_fitted = false;
  sheetMotion();
}

void DrawingSheetView::endSpaceMouse() {
  if (m_spaceMouseTimer != nullptr) {
    m_spaceMouseTimer->stop();
  }
  m_spaceMouseClock.invalidate();
  if (m_spaceMouseFrames > 0) {
    // For UI tests and support (app/COMMANDS.md, "Logs that UI tests
    // read"): what the motion did, the zoom as the sheet's scale now over
    // its scale before.
    const double zoom = m_spaceMouseStartZoom > 0.0 ? m_zoom / m_spaceMouseStartZoom : 1.0;
    qDebug().noquote() << QStringLiteral("Drawing sheet 3D mouse motion: %1 frame(s), panned %2 view heights, "
                                         "zoom %3x, %4 mode")
                              .arg(m_spaceMouseFrames)
                              .arg(m_spaceMousePanned, 0, 'f', 2)
                              .arg(zoom, 0, 'f', 2)
                              .arg(QLatin1String(spaceMouseModeId(m_spaceMouseMode)));
    logPlaces();
  }
  m_spaceMouseFrames = 0;
  // The sheet's picture painted again where the motion left it
  // (mitcad#3390).
  settleLater();
}

std::int64_t DrawingSheetView::spaceMouseNow() {
  if (!m_spaceMouseWheelClock.isValid()) {
    m_spaceMouseWheelClock.start();
  }
  return static_cast<std::int64_t>(m_spaceMouseWheelClock.elapsed());
}

void DrawingSheetView::spaceMouseInput(bool deflected) {
  m_spaceMouseWheel.motion(spaceMouseNow(), deflected);
}

void DrawingSheetView::setReverseZoomReader(std::function<bool()> reader) { m_reverseZoom = std::move(reader); }

int DrawingSheetView::layeredShades() {
  if (g_layeredShades <= 0) {
    bool given = false;
    const int asked = qEnvironmentVariableIntValue("MITCAD_SHADE_LAYER_AREAS", &given);
    g_layeredShades = given && asked > 0 ? asked : kLayeredShades;
  }
  return g_layeredShades;
}

void DrawingSheetView::setLayeredShades(int areas) { g_layeredShades = areas > 0 ? areas : kLayeredShades; }

void DrawingSheetView::setShadeScope(const QString& scope) { m_shadeScope = scope; }

QJsonObject DrawingSheetView::knownShading() const {
  QJsonObject out;
  const QString prefix = m_shadeScope + QLatin1Char('|');
  for (auto it = m_shadeLayers.cbegin(); it != m_shadeLayers.cend(); ++it) {
    if (it.key().startsWith(prefix) && (it->areas || !it->items.isEmpty())) {
      out.insert(it.key().mid(prefix.size()), it->key);
    }
  }
  return out;
}

int DrawingSheetView::shadeLayersPending() const {
  int pending = 0;
  for (const QString& slot : std::as_const(m_layeredGroups)) {
    const auto layer = m_shadeLayers.constFind(slot);
    if (layer != m_shadeLayers.constEnd() && (layer->busy || layer->image.isNull())) {
      ++pending;
    }
  }
  return pending;
}

QJsonArray DrawingSheetView::takeShadeLayers(const QJsonArray& groups, int* layeredAreas) {
  m_layeredGroups.clear();
  *layeredAreas = 0;
  QJsonArray out;
  bool missing = false;
  for (const QJsonValue& value : groups) {
    QJsonObject group = value.toObject();
    const QString key = group.value(QStringLiteral("shade_key")).toString();
    const int count = group.value(QStringLiteral("shade_count")).toInt();
    const QString id = group.value(QStringLiteral("id")).toString();
    const bool kept = group.value(QStringLiteral("shades_kept")).toBool();
    // A few areas are painted with the lines, as before.
    if (key.isEmpty() || count <= 0 || id.isEmpty() || (!kept && count < layeredShades())) {
      out.append(group);
      continue;
    }
    const QString slot = m_shadeScope + QLatin1Char('|') + id;
    auto layer = m_shadeLayers.find(slot);
    if (kept && (layer == m_shadeLayers.end() || layer->key != key || (!layer->areas && layer->items.isEmpty()))) {
      // Left out, yet not held: the sheet is asked again with them.
      qDebug().noquote() << QStringLiteral("Drawing shaded view %1: its areas are not held").arg(id);
      if (layer != m_shadeLayers.end()) {
        m_shadeLayers.erase(layer);
      }
      missing = true;
      out.append(group);
      continue;
    }
    const QJsonArray items = group.value(QStringLiteral("items")).toArray();
    if (layer == m_shadeLayers.end() || layer->key != key) {
      ShadeLayer fresh;
      fresh.key = key;
      fresh.count = count;
      fresh.items = items;
      layer = m_shadeLayers.insert(slot, fresh);
    }
    if (!kept) {
      // The lines after its areas.
      QJsonArray rest;
      for (qsizetype i = count; i < items.size(); ++i) {
        rest.append(items.at(i));
      }
      group.insert(QStringLiteral("items"), rest);
    }
    layer->used = ++m_shadeUse;
    m_layeredGroups.insert(id, slot);
    *layeredAreas += layer->count;
    out.append(group);
  }
  // Other sheets' layers: without their pictures; the least recently used
  // go beyond kKeptShadeAreas areas.
  QSet<QString> shown;
  for (const QString& slot : std::as_const(m_layeredGroups)) {
    shown.insert(slot);
  }
  std::vector<std::pair<quint64, QString>> others;
  for (auto it = m_shadeLayers.begin(); it != m_shadeLayers.end(); ++it) {
    if (!shown.contains(it.key())) {
      it->image = QImage();
      it->wanted.reset();
      others.emplace_back(it->used, it.key());
    }
  }
  std::sort(others.begin(), others.end(),
            [](const std::pair<quint64, QString>& a, const std::pair<quint64, QString>& b) { return a.first > b.first; });
  qint64 keptAreas = 0;
  for (const std::pair<quint64, QString>& other : others) {
    const auto it = m_shadeLayers.find(other.second);
    keptAreas += it->count;
    if (keptAreas > kKeptShadeAreas) {
      m_shadeLayers.erase(it);
    }
  }
  if (missing) {
    // After this answer is shown.
    QTimer::singleShot(0, this, [this] { emit shadingMissing(); });
  }
  return out;
}

void DrawingSheetView::prepareShadeLayers(const ShadeFrame& frame) {
  if (m_layeredGroups.isEmpty()) {
    return;
  }
  int reused = 0;
  int painting = 0;
  for (const QString& slot : std::as_const(m_layeredGroups)) {
    const auto layer = m_shadeLayers.find(slot);
    if (layer == m_shadeLayers.end()) {
      continue;
    }
    if (!layer->image.isNull() && layer->frame == frame) {
      ++reused;
      continue;
    }
    ++painting;
    layer->wanted = frame;
    if (!layer->busy) {
      startShadeLayer(slot);
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing shaded layers: %1 reused, %2 painting").arg(reused).arg(painting);
}

void DrawingSheetView::startShadeLayer(const QString& slot) {
  const auto layer = m_shadeLayers.find(slot);
  if (layer == m_shadeLayers.end() || !layer->wanted) {
    return;
  }
  if (!m_self) {
    m_self = std::make_shared<QPointer<DrawingSheetView>>(this);
  }
  layer->busy = true;
  const ShadeFrame frame = *layer->wanted;
  layer->wanted.reset();
  std::shared_ptr<const ShadeAreas> areas = layer->areas;
  QJsonArray items = areas ? QJsonArray() : layer->items;
  const int count = layer->count;
  const QString key = layer->key;
  const std::shared_ptr<QPointer<DrawingSheetView>> self = m_self;
  // Read (the first time) and painted off the window's thread; handed back
  // to it when done.
  QThreadPool::globalInstance()->start([self, slot, key, areas, items, count, frame]() mutable {
    QElapsedTimer clock;
    clock.start();
    qint64 readMs = -1;
    if (!areas) {
      areas = std::make_shared<const ShadeAreas>(readShadeAreas(items, count));
      items = QJsonArray();
      readMs = clock.restart();
    }
    const QImage image = paintShadeLayer(*areas, frame);
    const qint64 paintMs = clock.elapsed();
    QCoreApplication* app = QCoreApplication::instance();
    if (app == nullptr) {
      return;
    }
    QMetaObject::invokeMethod(
        app,
        [self, slot, key, areas, image, frame, readMs, paintMs] {
          if (DrawingSheetView* view = self->data()) {
            view->shadeLayerDone(slot, key, areas, image, frame, readMs, paintMs);
          }
        },
        Qt::QueuedConnection);
  });
}

void DrawingSheetView::shadeLayerDone(const QString& slot, const QString& key,
                                      const std::shared_ptr<const ShadeAreas>& areas, const QImage& image,
                                      const ShadeFrame& frame, qint64 readMs, qint64 paintMs) {
  const auto layer = m_shadeLayers.find(slot);
  if (layer == m_shadeLayers.end() || layer->key != key) {
    return; // another shading came meanwhile
  }
  layer->busy = false;
  if (!layer->areas) {
    layer->areas = areas;
    layer->items = QJsonArray();
  }
  ++m_shadeLayerPaints;
  bool shown = false;
  for (const QString& own : std::as_const(m_layeredGroups)) {
    shown = shown || own == slot;
  }
  const QString group = slot.mid(slot.lastIndexOf(QLatin1Char('|')) + 1);
  qDebug().noquote() << QStringLiteral("Drawing shaded view %1: %2 areas, %3painted in %4 ms")
                            .arg(group)
                            .arg(areas->size())
                            .arg(readMs >= 0 ? QStringLiteral("read in %1 ms, ").arg(readMs) : QString())
                            .arg(paintMs);
  if (!shown) {
    layer->wanted.reset();
    return; // another sheet now: its picture is not kept
  }
  layer->image = image;
  layer->frame = frame;
  const bool again = layer->wanted.has_value() && *layer->wanted != frame;
  if (!again) {
    layer->wanted.reset();
  }
  // The sheet's picture painted again with it.
  m_sheetPainted = false;
  m_paintWhy = QStringLiteral("shading ready");
  update();
  if (again) {
    startShadeLayer(slot);
  }
}

void DrawingSheetView::paintShadeLayerOf(QPainter& painter, const ShadeLayer& layer, bool dim, const QPointF& place,
                                         double factor) const {
  // The painter in the widget's coordinates.
  if (dim) {
    // Scaled about the view's place as its lines are, and lighter as they
    // are: a third of its paint over the white paper.
    const QPointF at = toWidget(place);
    painter.translate(at);
    painter.scale(factor, factor);
    painter.translate(-at);
    painter.setOpacity(1.0 / 3.0);
  }
  if (layer.frame.zoom > 0.0 && (layer.frame.zoom != m_zoom || layer.frame.origin != m_origin)) {
    // Painted at another zoom or origin: its points where their sheet
    // points are now, scaled smoothly, until it is painted again.
    const double k = m_zoom / layer.frame.zoom;
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.translate(m_origin);
    painter.scale(k, k);
    painter.translate(-layer.frame.origin);
  }
  painter.drawImage(layer.frame.at, layer.image);
}

// The background round the paper (mitcad#4737: the Model tab's too).
QColor DrawingSheetView::backgroundColor(const QPalette& palette) {
  return isDarkPalette(palette) ? kDarkBackground : kBackground;
}

} // namespace mitcad::drawings
