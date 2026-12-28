// SPDX-License-Identifier: MIT
// Trace Image (mitcad#2674; app/COMMANDS.md "Trace Image"): the sketch's
// command that turns an image reference lying on the sketch's plane (or a
// plane parallel to it) into the sketch's own curves. Its panel chooses the
// image and the Mode and holds the settings; the pointer in the view is the
// command's (CommandDef::sketchPointer): a click on another image chooses
// it, a box is dragged or a region painted (Region), clicks fix a path
// that follows the image's strongest edge, the piece to the pointer shown
// live (Magnetic), or a corridor is brushed along the line wanted (Brush
// Corridor). The preview runs the model's `trace_image_reference`
// (core/model-api/src/reference/app-and-agents.md, "Trace Image") with the panel's
// settings, so the curves show in the sketch as they will be made, and OK
// keeps them as one undo step; the image is not changed. The live piece of
// a magnetic path is the model's `image_reference_trace` query, read in
// the background.
#include "Commands.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/LengthUnits.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchGeometry.hpp"
#include "../sketch/SketchModel.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kTraceImageChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Whole Image"),   QT_TRANSLATE_NOOP("Choice", "Region"),
    QT_TRANSLATE_NOOP("Choice", "Magnetic"),      QT_TRANSLATE_NOOP("Choice", "Brush Corridor"),
    QT_TRANSLATE_NOOP("Choice", "Box"),           QT_TRANSLATE_NOOP("Choice", "Paint"),
    QT_TRANSLATE_NOOP("Choice", "Automatic"),     QT_TRANSLATE_NOOP("Choice", "Outlines"),
    QT_TRANSLATE_NOOP("Choice", "Middle Lines"),  QT_TRANSLATE_NOOP("Choice", "Edges"),
    QT_TRANSLATE_NOOP("Choice", "Lines and Arcs"), QT_TRANSLATE_NOOP("Choice", "With Splines"),
};

namespace mitcad {
namespace {

using sketch::SketchController;
using sketch::V2;

// The inputs' keys.
const char* const kImage = "image";
const char* const kMode = "mode";
const char* const kRegion = "region";
const char* const kDetect = "detect";
const char* const kLevel = "level";
const char* const kTolerance = "tolerance";
const char* const kCorner = "corner_angle";
const char* const kCurves = "curves";
const char* const kLeast = "least_size";
const char* const kSensitivity = "sensitivity";
const char* const kBrush = "brush_width";
// The hidden input that holds what the pointer gave: {"box": …},
// {"strokes": …}, {"points": …, "closed": …} or {"corridor": …}.
const char* const kPath = "path";

QString key(const char* name) { return QString::fromLatin1(name); }

constexpr double kPi = 3.14159265358979323846;
// A press that moves further than this (view pixels) is a drag; a click
// this near a magnetic path's first point closes it.
constexpr double kDragPixels = 4.0;
constexpr double kClosePixels = 8.0;
// A brushed stroke keeps a point at most every so many view pixels.
constexpr double kStrokePixels = 2.0;
// A brush's width when the panel leaves it empty, in the image's pixels.
constexpr double kBrushImagePixels = 12.0;

// An image reference on the sketch's plane, as the sketch sees it.
struct PlaneImage {
  QString name;
  QString label;
  std::array<V2, 4> corners{}; // top left, top right, bottom right, bottom left
  double pixel = 0.0;          // the size of its pixel (mm)
};

// The image references that lie on the sketch's plane or a plane parallel
// to it, in the model's order; none while the model computes.
std::vector<PlaneImage> imagesOnPlane(SketchController& c) {
  std::vector<PlaneImage> images;
  if (!c.isActive() || c.host().modelBusy()) {
    return images;
  }
  QJsonArray all;
  try {
    all = c.host().query({{QStringLiteral("query"), QStringLiteral("image_references")}}).toArray();
  } catch (const std::exception&) {
    return images;
  }
  const geometry::Frame& frame = c.model().frame;
  const gp_Vec normal(frame.normal());
  for (const QJsonValue& value : all) {
    const QJsonObject image = value.toObject();
    const QJsonArray corners = image.value(QStringLiteral("corners")).toArray();
    if (corners.size() != 4) {
      continue; // its plane is not there
    }
    std::array<gp_Pnt, 4> at;
    for (qsizetype k = 0; k < 4; ++k) {
      const QJsonArray p = corners.at(k).toArray();
      at[static_cast<std::size_t>(k)] = gp_Pnt(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
    }
    const gp_Vec along(at[0], at[1]);
    const gp_Vec down(at[0], at[3]);
    const gp_Vec across = along.Crossed(down);
    if (across.Magnitude() <= 1e-12 || std::abs(across.Dot(normal)) < (1.0 - 1e-6) * across.Magnitude()) {
      continue; // not parallel to the sketch's plane
    }
    PlaneImage plane;
    plane.name = image.value(QStringLiteral("name")).toString();
    const QString file = image.value(QStringLiteral("file_name")).toString();
    plane.label = file.isEmpty() ? plane.name : QStringLiteral("%1 (%2)").arg(plane.name, file);
    for (std::size_t k = 0; k < 4; ++k) {
      plane.corners[k] = sketch::toSketch(frame, at[k]);
    }
    const int width = image.value(QStringLiteral("pixels")).toArray().at(0).toInt();
    plane.pixel = width > 0 ? along.Magnitude() / width : 0.0;
    if (!plane.name.isEmpty()) {
      images.push_back(plane);
    }
  }
  return images;
}

// Whether a sketch point lies on the image (inside its four corners).
bool onImage(const PlaneImage& image, const V2& p) {
  double sign = 0.0;
  for (std::size_t k = 0; k < 4; ++k) {
    const V2& a = image.corners[k];
    const V2& b = image.corners[(k + 1) % 4];
    const double side = sketch::cross(b - a, p - a);
    if (side * sign < 0.0) {
      return false;
    }
    if (side != 0.0) {
      sign = side;
    }
  }
  return true;
}

QJsonArray pointJson(const V2& p) {
  // A tenth of a micrometre: short texts, far below any image's pixel.
  const auto rounded = [](double v) { return std::round(v * 1e4) / 1e4; };
  return {rounded(p.x), rounded(p.y)};
}

QJsonArray polylineJson(const std::vector<V2>& points) {
  QJsonArray line;
  for (const V2& p : points) {
    line.append(pointJson(p));
  }
  return line;
}

std::vector<V2> pointsOf(const QJsonValue& value) {
  std::vector<V2> points;
  for (const QJsonValue& p : value.toArray()) {
    const QJsonArray xy = p.toArray();
    points.push_back(V2{xy.at(0).toDouble(), xy.at(1).toDouble()});
  }
  return points;
}

QJsonObject pathOf(const CommandState& s) {
  const QJsonDocument document = QJsonDocument::fromJson(s.text(key(kPath)).toUtf8());
  return document.isObject() ? document.object() : QJsonObject();
}

QString pathText(const QJsonObject& path) {
  return path.isEmpty() ? QString() : QString::fromUtf8(QJsonDocument(path).toJson(QJsonDocument::Compact));
}

std::vector<std::array<double, 2>> guidePoints(const std::vector<V2>& points) {
  std::vector<std::array<double, 2>> guide;
  guide.reserve(points.size());
  for (const V2& p : points) {
    guide.push_back({p.x, p.y});
  }
  return guide;
}

bool isMode(const CommandState& s, const char* mode) { return s.choice(key(kMode)) == QString::fromLatin1(mode); }
bool painting(const CommandState& s) {
  return isMode(s, "region") && s.choice(key(kRegion)) == QStringLiteral("paint");
}
bool boxing(const CommandState& s) { return isMode(s, "region") && !painting(s); }
bool brushing(const CommandState& s) { return painting(s) || isMode(s, "corridor"); }
bool findsOutlines(const CommandState& s) { return isMode(s, "whole") || isMode(s, "region"); }

// What the command keeps while its panel is open beside the inputs.
struct TraceLive {
  std::vector<PlaneImage> images;
  // The answer of the preview shown, empty while none is.
  QJsonObject answer;
  // A left press the command took: where, whether it moved further than a
  // click, the stroke or the box it drags; after a double-click its
  // release changes nothing.
  bool pressed = false;
  bool dragged = false;
  V2 pressAt;
  std::vector<V2> stroke;
  // The pointer on the sketch plane, none off it.
  std::optional<V2> cursor;
  // The magnetic path's live piece from its last point to the pointer, as
  // last read; whether a read is under way, where the pointer went
  // meanwhile, and the path's generation (older reads are dropped).
  std::vector<V2> live;
  bool reading = false;
  std::optional<V2> wanted;
  int generation = 0;
  QString loggedLive;
};

const PlaneImage* chosenImage(const TraceLive& live, const CommandState& s) {
  const QString name = s.choice(key(kImage));
  for (const PlaneImage& image : live.images) {
    if (image.name == name) {
      return &image;
    }
  }
  return nullptr;
}

// The brush's width (mm): the panel's, else twelve of the image's pixels.
double brushWidth(const TraceLive& live, const CommandState& s) {
  if (!s.text(key(kBrush)).trimmed().isEmpty()) {
    const double width = s.value(key(kBrush));
    if (std::isfinite(width) && width > 0.0) {
      return width;
    }
  }
  const PlaneImage* image = chosenImage(live, s);
  return image != nullptr && image->pixel > 0.0 ? kBrushImagePixels * image->pixel : 1.0;
}

// The image under a click that is not the one chosen, when the click is
// not on the chosen one; null otherwise.
const PlaneImage* otherImageAt(const TraceLive& live, const CommandState& s, const V2& at) {
  const PlaneImage* chosen = chosenImage(live, s);
  if (chosen != nullptr && onImage(*chosen, at)) {
    return nullptr;
  }
  for (const PlaneImage& image : live.images) {
    if (&image != chosen && onImage(image, at)) {
      return &image;
    }
  }
  return nullptr;
}

// The settings every trace sends, as the panel has them.
void addSettings(QJsonObject& command, const CommandState& s) {
  const auto given = [&s](const char* id) { return !s.text(key(id)).trimmed().isEmpty(); };
  const auto number = [&s](const char* id) { return s.value(key(id)); };
  if (findsOutlines(s)) {
    command.insert(QStringLiteral("detect"), s.choice(key(kDetect)));
    if (given(kLevel) && std::isfinite(number(kLevel))) {
      command.insert(QStringLiteral("level"), number(kLevel));
    }
  }
  if (given(kTolerance) && std::isfinite(number(kTolerance))) {
    command.insert(QStringLiteral("tolerance"), number(kTolerance));
  }
  if (std::isfinite(number(kCorner))) {
    command.insert(QStringLiteral("corner_angle"), number(kCorner) * 180.0 / kPi);
  }
  command.insert(QStringLiteral("curves"), s.choice(key(kCurves)));
  if (given(kLeast) && std::isfinite(number(kLeast))) {
    command.insert(QStringLiteral("least_size"), number(kLeast));
  }
  if (std::isfinite(number(kSensitivity))) {
    command.insert(QStringLiteral("sensitivity"), number(kSensitivity));
  }
}

// The live piece of a magnetic path from `from` to where the pointer went
// (live.wanted), read in the background; when the pointer moved on
// meanwhile, read again from there.
void readLive(const std::shared_ptr<TraceLive>& live, SketchController& c, const QJsonObject& query,
              const V2& from) {
  if (!live->wanted || live->reading) {
    return;
  }
  const V2 to = *live->wanted;
  live->wanted.reset();
  QJsonObject ask = query;
  ask.insert(QStringLiteral("points"), QJsonArray{pointJson(from), pointJson(to)});
  live->reading = true;
  const int generation = live->generation;
  auto answer = std::make_shared<QJsonValue>();
  const bool started = c.host().queryInBackground(
      ask, [answer](const QJsonValue& read) { *answer = read; }, &c,
      [live, answer, generation, &c, query, from, to](bool read, const QString& error) {
        live->reading = false;
        if (generation != live->generation) {
          return;
        }
        if (!read && error.isEmpty()) {
          // It gave way to the model's work: asked again at the next move.
          if (!live->wanted) {
            live->wanted = to;
          }
          return;
        }
        // The path traced before fitting; a straight piece where no edge
        // was found.
        const QJsonArray paths = answer->toObject().value(QStringLiteral("paths")).toArray();
        live->live = error.isEmpty() && !paths.isEmpty()
                         ? pointsOf(paths.first().toObject().value(QStringLiteral("points")))
                         : std::vector<V2>{from, to};
        const QString logged = QStringLiteral("Trace Image live path: %1 points to (%2, %3)")
                                   .arg(live->live.size())
                                   .arg(to.x, 0, 'f', 2)
                                   .arg(to.y, 0, 'f', 2);
        if (logged != live->loggedLive) {
          live->loggedLive = logged;
          qDebug().noquote() << logged;
        }
        c.commandGuidesChanged();
        readLive(live, c, query, from);
      });
  if (!started) {
    live->reading = false;
    live->wanted = to;
  }
}

// The pointer moved on the plane while a magnetic path has points: its
// live piece follows.
void followPointer(const std::shared_ptr<TraceLive>& live, SketchController& c, const CommandState& s,
                   const V2& at) {
  const std::vector<V2> points = pointsOf(pathOf(s).value(QStringLiteral("points")));
  const PlaneImage* image = chosenImage(*live, s);
  if (points.empty() || image == nullptr) {
    live->live.clear();
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("image_reference_trace")},
                    {QStringLiteral("name"), image->name},
                    {QStringLiteral("sketch"), c.uid()},
                    {QStringLiteral("mode"), QStringLiteral("magnetic")},
                    // The piece as it runs, nothing left out for its size.
                    {QStringLiteral("least_size"), 0.0},
                    {QStringLiteral("constraints"), false}};
  if (std::isfinite(s.value(key(kSensitivity)))) {
    query.insert(QStringLiteral("sensitivity"), s.value(key(kSensitivity)));
  }
  live->wanted = at;
  readLive(live, c, query, points.back());
}

// A magnetic path's points changed: the live piece starts again.
void newPiece(TraceLive& live) {
  ++live.generation;
  live.live.clear();
  live.reading = false;
  live.wanted.reset();
}

using Choose = std::function<void(const QString&, const QString&)>;

void setPath(const Choose& choose, const QJsonObject& path) { choose(key(kPath), pathText(path)); }

SketchPointerAnswer pointerEvent(const std::shared_ptr<TraceLive>& live, SketchController& c,
                                 const SketchPointerEvent& e, const CommandState& s, const Choose& choose) {
  const V2 at{e.at[0], e.at[1]};
  QJsonObject path = pathOf(s);
  const bool magnetic = isMode(s, "magnetic");
  switch (e.type) {
  case SketchPointerEvent::Type::Move:
    live->cursor = e.onPlane ? std::optional<V2>(at) : std::nullopt;
    if (live->pressed && e.leftHeld) {
      live->dragged = live->dragged || sketch::dist(at, live->pressAt) > kDragPixels * e.pixel;
      if (brushing(s)) {
        if (live->stroke.empty() || sketch::dist(at, live->stroke.back()) >= kStrokePixels * e.pixel) {
          live->stroke.push_back(at);
        }
      } else if (boxing(s)) {
        live->stroke = {live->pressAt, at};
      }
      return SketchPointerAnswer::Taken;
    }
    if (magnetic && e.onPlane) {
      followPointer(live, c, s, at);
    }
    return SketchPointerAnswer::Taken;
  case SketchPointerEvent::Type::Leave:
    live->cursor.reset();
    return SketchPointerAnswer::Taken;
  case SketchPointerEvent::Type::Press:
    live->pressed = true;
    live->dragged = false;
    live->pressAt = at;
    live->stroke = brushing(s) ? std::vector<V2>{at} : std::vector<V2>{};
    return SketchPointerAnswer::Taken;
  case SketchPointerEvent::Type::DoubleClick: {
    // The click before it fixed its point: a magnetic path with two or
    // more ends there.
    live->pressed = false;
    live->stroke.clear();
    const std::vector<V2> points = pointsOf(path.value(QStringLiteral("points")));
    if (magnetic && points.size() >= 2) {
      qDebug().noquote() << QStringLiteral("Trace Image magnetic path ended: %1 points").arg(points.size());
      return SketchPointerAnswer::Finish;
    }
    return SketchPointerAnswer::Taken;
  }
  case SketchPointerEvent::Type::Release: {
    if (!live->pressed) {
      return SketchPointerAnswer::Taken; // a double-click's release
    }
    live->pressed = false;
    std::vector<V2> stroke = std::move(live->stroke);
    live->stroke.clear();
    if (!live->dragged) {
      // A click on another image chooses it.
      if (const PlaneImage* other = otherImageAt(*live, s, at)) {
        qDebug().noquote() << QStringLiteral("Trace Image image picked in the view: %1").arg(other->name);
        newPiece(*live);
        choose(key(kImage), other->name);
        return SketchPointerAnswer::Taken;
      }
    }
    if (magnetic) {
      std::vector<V2> points = pointsOf(path.value(QStringLiteral("points")));
      newPiece(*live);
      if (points.size() >= 2 && sketch::dist(at, points.front()) <= kClosePixels * e.pixel) {
        path.insert(QStringLiteral("closed"), true);
        qDebug().noquote() << QStringLiteral("Trace Image magnetic path closed: %1 points").arg(points.size());
        setPath(choose, path);
        return SketchPointerAnswer::Finish;
      }
      points.push_back(at);
      path = QJsonObject{{QStringLiteral("points"), polylineJson(points)}, {QStringLiteral("closed"), false}};
      qDebug().noquote() << QStringLiteral("Trace Image magnetic point %1 at (%2, %3)")
                                .arg(points.size())
                                .arg(at.x, 0, 'f', 3)
                                .arg(at.y, 0, 'f', 3);
      setPath(choose, path);
      return SketchPointerAnswer::Taken;
    }
    if (boxing(s) && live->dragged) {
      path = QJsonObject{{QStringLiteral("box"), QJsonArray{pointJson(live->pressAt), pointJson(at)}}};
      qDebug().noquote() << QStringLiteral("Trace Image region box (%1, %2) to (%3, %4)")
                                .arg(live->pressAt.x, 0, 'f', 3)
                                .arg(live->pressAt.y, 0, 'f', 3)
                                .arg(at.x, 0, 'f', 3)
                                .arg(at.y, 0, 'f', 3);
      setPath(choose, path);
    } else if (painting(s)) {
      // A click paints a dot.
      if (stroke.size() < 2) {
        stroke = {at, at};
      }
      QJsonArray strokes = path.value(QStringLiteral("strokes")).toArray();
      strokes.append(polylineJson(stroke));
      qDebug().noquote() << QStringLiteral("Trace Image region painted: %1 strokes").arg(strokes.size());
      setPath(choose, QJsonObject{{QStringLiteral("strokes"), strokes}});
    } else if (isMode(s, "corridor") && live->dragged && stroke.size() >= 2) {
      qDebug().noquote() << QStringLiteral("Trace Image corridor brushed: %1 points from (%2, %3) to (%4, %5)")
                                .arg(stroke.size())
                                .arg(stroke.front().x, 0, 'f', 3)
                                .arg(stroke.front().y, 0, 'f', 3)
                                .arg(stroke.back().x, 0, 'f', 3)
                                .arg(stroke.back().y, 0, 'f', 3);
      setPath(choose, QJsonObject{{QStringLiteral("corridor"), polylineJson(stroke)}});
    }
    return SketchPointerAnswer::Taken;
  }
  case SketchPointerEvent::Type::Key: {
    if (e.key != Qt::Key_Backspace) {
      return SketchPointerAnswer::Ignored;
    }
    // Backspace takes back the last piece: a magnetic path's last point, a
    // painted region's last stroke.
    if (magnetic) {
      std::vector<V2> points = pointsOf(path.value(QStringLiteral("points")));
      if (points.empty()) {
        return SketchPointerAnswer::Ignored;
      }
      points.pop_back();
      newPiece(*live);
      qDebug().noquote() << QStringLiteral("Trace Image magnetic point taken back: %1 left").arg(points.size());
      setPath(choose, points.empty() ? QJsonObject()
                                     : QJsonObject{{QStringLiteral("points"), polylineJson(points)},
                                                   {QStringLiteral("closed"), false}});
      if (live->cursor) {
        followPointer(live, c, s, *live->cursor);
      }
      return SketchPointerAnswer::Taken;
    }
    if (painting(s)) {
      QJsonArray strokes = path.value(QStringLiteral("strokes")).toArray();
      if (strokes.isEmpty()) {
        return SketchPointerAnswer::Ignored;
      }
      strokes.removeLast();
      qDebug().noquote() << QStringLiteral("Trace Image painted stroke taken back: %1 left").arg(strokes.size());
      setPath(choose, strokes.isEmpty() ? QJsonObject() : QJsonObject{{QStringLiteral("strokes"), strokes}});
      return SketchPointerAnswer::Taken;
    }
    return SketchPointerAnswer::Ignored;
  }
  }
  return SketchPointerAnswer::Ignored;
}

std::vector<SketchGuide> guidesOf(const TraceLive& live, const CommandState& s) {
  std::vector<SketchGuide> guides;
  const QJsonObject path = pathOf(s);
  const auto add = [&guides](SketchGuide::Style style, const std::vector<V2>& points, bool closed = false,
                             double width = 0.0) {
    if (points.empty()) {
      return;
    }
    SketchGuide guide;
    guide.style = style;
    guide.points = guidePoints(points);
    guide.closed = closed;
    guide.width = width;
    guides.push_back(std::move(guide));
  };
  if (isMode(s, "magnetic")) {
    const std::vector<V2> points = pointsOf(path.value(QStringLiteral("points")));
    if (!points.empty() && !path.value(QStringLiteral("closed")).toBool()) {
      if (!live.live.empty()) {
        add(SketchGuide::Style::Line, live.live);
      } else if (live.cursor) {
        add(SketchGuide::Style::Outline, {points.back(), *live.cursor});
      }
    }
    add(SketchGuide::Style::Points, points);
  } else if (boxing(s)) {
    std::vector<V2> box = live.pressed ? live.stroke : pointsOf(path.value(QStringLiteral("box")));
    if (box.size() == 2) {
      const V2 a = box[0];
      const V2 b = box[1];
      add(SketchGuide::Style::Outline, {a, V2{b.x, a.y}, b, V2{a.x, b.y}}, true);
    }
  } else if (brushing(s)) {
    const double width = brushWidth(live, s);
    if (painting(s)) {
      for (const QJsonValue& stroke : path.value(QStringLiteral("strokes")).toArray()) {
        add(SketchGuide::Style::Band, pointsOf(stroke), false, width);
      }
    } else if (!live.pressed) {
      add(SketchGuide::Style::Band, pointsOf(path.value(QStringLiteral("corridor"))), false, width);
    }
    if (live.pressed) {
      add(SketchGuide::Style::Band, live.stroke, false, width);
    }
  }
  return guides;
}

// What a preview's answer made, in words: "4 lines, 1 arc; 1 closed
// outline; within 0.120 mm of the image". Empty for no answer.
QString summaryOf(const QJsonObject& answer, const QString& unit) {
  if (answer.isEmpty()) {
    return {};
  }
  QStringList made;
  const auto count = [&answer](const char* field) { return answer.value(QString::fromLatin1(field)).toInt(); };
  if (count("lines") > 0) {
    made << QObject::tr("%n line(s)", nullptr, count("lines"));
  }
  if (count("arcs") > 0) {
    made << QObject::tr("%n arc(s)", nullptr, count("arcs"));
  }
  if (count("circles") > 0) {
    made << QObject::tr("%n circle(s)", nullptr, count("circles"));
  }
  if (count("splines") > 0) {
    made << QObject::tr("%n spline(s)", nullptr, count("splines"));
  }
  QStringList parts{made.join(QStringLiteral(", "))};
  if (count("loops") > 0) {
    parts << QObject::tr("%n closed outline(s)", nullptr, count("loops"));
  }
  parts << QObject::tr("within %1 of the image", "Trace Image: the curves' largest distance from the traced path")
               .arg(lengthInUnit(answer.value(QStringLiteral("deviation")).toDouble(), unit));
  if (count("left_out") > 0) {
    parts << QObject::tr("%n small piece(s) left out", nullptr, count("left_out"));
  }
  return parts.join(QStringLiteral("; "));
}

// The same for the log, in English.
QString logOf(const QJsonObject& answer) {
  if (answer.isEmpty()) {
    return QStringLiteral("none");
  }
  return QStringLiteral("%1 lines, %2 arcs, %3 circles, %4 splines, %5 closed, deviation %6 mm, tolerance %7 mm")
      .arg(answer.value(QStringLiteral("lines")).toInt())
      .arg(answer.value(QStringLiteral("arcs")).toInt())
      .arg(answer.value(QStringLiteral("circles")).toInt())
      .arg(answer.value(QStringLiteral("splines")).toInt())
      .arg(answer.value(QStringLiteral("loops")).toInt())
      .arg(answer.value(QStringLiteral("deviation")).toDouble(), 0, 'f', 3)
      .arg(answer.value(QStringLiteral("tolerance")).toDouble(), 0, 'f', 3);
}

void addTraceImage(CommandRegistry& registry, SketchController& c) {
  auto live = std::make_shared<TraceLive>();
  CommandDef def;
  def.id = QStringLiteral("sketch.trace_image");
  def.name = QObject::tr("Trace Image");
  def.icon = QStringLiteral("trace-image");
  def.kind = CommandDef::Kind::Feature;
  def.mode = CommandDef::Mode::Sketch;
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Turns an image reference on the sketch's plane into sketch curves");
  def.keywords = {QStringLiteral("image"),          QStringLiteral("trace"),     QStringLiteral("vectorize"),
                  QStringLiteral("scan"),           QStringLiteral("outline"),   QStringLiteral("magnetic"),
                  QStringLiteral("live wire"),      QStringLiteral("edge"),      QStringLiteral("picture")};
  def.enabled = [&c] { return !imagesOnPlane(c).empty(); };
  def.disabledReason = [] { return QObject::tr("No image reference lies on the sketch's plane"); };
  const auto clearPath = [live](CommandState& s, const CommandContext&) {
    s.setText(key(kPath), QString());
    newPiece(*live);
  };
  const auto never = [](const CommandState&) { return false; };
  def.inputs = {
      choiceInput(key(kImage), QObject::tr("Image"), {}, QString())
          .withChoices([live](const CommandState&) {
            QVector<QPair<QString, QString>> choices;
            for (const PlaneImage& image : live->images) {
              choices.append({image.name, image.label});
            }
            return choices;
          })
          .withOnChange(clearPath)
          .withTooltip(QObject::tr("The image traced; a click on another image in the view chooses it")),
      choiceInput(key(kMode), QObject::tr("Mode"),
                  {{QStringLiteral("whole"), QStringLiteral("Whole Image")},
                   {QStringLiteral("region"), QStringLiteral("Region")},
                   {QStringLiteral("magnetic"), QStringLiteral("Magnetic")},
                   {QStringLiteral("corridor"), QStringLiteral("Brush Corridor")}},
                  QStringLiteral("whole"))
          .withOnChange(clearPath)
          .withTooltip(QObject::tr("Whole Image: all; Region: an area; Magnetic: an edge by clicks; "
                                   "Brush Corridor: a brushed edge")),
      choiceInput(key(kRegion), QObject::tr("Region"),
                  {{QStringLiteral("box"), QStringLiteral("Box")}, {QStringLiteral("paint"), QStringLiteral("Paint")}},
                  QStringLiteral("box"))
          .withOnChange(clearPath)
          .withVisible([](const CommandState& s) { return isMode(s, "region"); })
          .withTooltip(QObject::tr("Box: drag over the part to trace. Paint: brush over it")),
      choiceInput(key(kDetect), QObject::tr("Trace"),
                  {{QStringLiteral("auto"), QStringLiteral("Automatic")},
                   {QStringLiteral("outline"), QStringLiteral("Outlines")},
                   {QStringLiteral("centerline"), QStringLiteral("Middle Lines")},
                   {QStringLiteral("edges"), QStringLiteral("Edges")}},
                  QStringLiteral("auto"))
          .withVisible(findsOutlines)
          .withTooltip(QObject::tr("Outlines of the ink, middle lines of thin strokes, or the edges of a photo")),
      valueInput(key(kLevel), QObject::tr("Ink Level"), ValueKind::Unitless, QString())
          .withSlider(0.0, 1.0)
          .withAuto([live](const CommandState&, const CommandContext&) {
            const QJsonValue level = live->answer.value(QStringLiteral("level"));
            return level.isDouble() ? QObject::tr("Automatic (%1)").arg(level.toDouble(), 0, 'f', 2)
                                    : QObject::tr("Automatic");
          })
          .withVisible([](const CommandState& s) {
            return findsOutlines(s) && s.choice(key(kDetect)) != QStringLiteral("edges");
          })
          .withTooltip(QObject::tr("The brightness where the ink ends, from 0 for black to 1 for white")),
      valueInput(key(kTolerance), QObject::tr("Straightness"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("1.5 image pixels"); })
          .withTooltip(QObject::tr("How far the curves may run from the image: larger gives straighter curves")),
      valueInput(key(kCorner), QObject::tr("Corner Angle"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withTooltip(QObject::tr("A sharper turn than this is kept as a corner")),
      choiceInput(key(kCurves), QObject::tr("Curves"),
                  {{QStringLiteral("lines_arcs"), QStringLiteral("Lines and Arcs")},
                   {QStringLiteral("splines"), QStringLiteral("With Splines")}},
                  QStringLiteral("lines_arcs"))
          .withTooltip(QObject::tr("With Splines: a free-form stretch becomes one spline")),
      valueInput(key(kLeast), QObject::tr("Least Size"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("10 image pixels"); })
          .withTooltip(QObject::tr("Outlines and lines smaller than this are left out")),
      valueInput(key(kSensitivity), QObject::tr("Edge Sensitivity"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withSlider(0.0, 1.0)
          .withVisible([](const CommandState& s) {
            return !findsOutlines(s) || s.choice(key(kDetect)) == QStringLiteral("edges");
          })
          .withTooltip(QObject::tr("Higher finds fainter edges")),
      valueInput(key(kBrush), QObject::tr("Brush Width"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("12 image pixels"); })
          .withVisible(brushing)
          .withTooltip(QObject::tr("How wide the brush paints")),
      // No tooltip: never shown, it only holds the traced path.
      textInput(key(kPath), QObject::tr("Traced Path")).withVisible(never),
  };
  def.init = [live, &c](CommandState& s, const CommandContext&) {
    newPiece(*live);
    live->answer = {};
    live->pressed = false;
    live->stroke.clear();
    live->cursor.reset();
    live->images = imagesOnPlane(c);
    if (chosenImage(*live, s) == nullptr && !live->images.empty()) {
      s.setChoice(key(kImage), live->images.front().name);
    }
    QStringList names;
    for (const PlaneImage& image : live->images) {
      names << image.name;
    }
    qDebug().noquote() << QStringLiteral("Trace Image images on the sketch's plane: %1")
                              .arg(names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
  };
  def.modelChanged = [live, &c](CommandState& s, const CommandContext&) {
    std::vector<PlaneImage> images = imagesOnPlane(c);
    if (!images.empty()) {
      live->images = std::move(images);
    }
    if (chosenImage(*live, s) == nullptr && !live->images.empty()) {
      s.setChoice(key(kImage), live->images.front().name);
    }
  };
  def.build = [live, &c](const CommandState& s, const CommandContext&) -> Built {
    const PlaneImage* image = chosenImage(*live, s);
    if (image == nullptr) {
      return Built::failure(QObject::tr("No image reference lies on the sketch's plane."), key(kImage));
    }
    QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("trace_image_reference")},
                    {QStringLiteral("name"), image->name},
                    {QStringLiteral("sketch"), c.uid()},
                    {QStringLiteral("mode"), s.choice(key(kMode))}};
    const QJsonObject path = pathOf(s);
    if (isMode(s, "region")) {
      if (painting(s)) {
        if (path.value(QStringLiteral("strokes")).toArray().isEmpty()) {
          return Built::asking(QObject::tr("Paint over the part of the image to trace."));
        }
        cmd.insert(QStringLiteral("strokes"), path.value(QStringLiteral("strokes")));
        cmd.insert(QStringLiteral("brush_width"), brushWidth(*live, s));
      } else {
        if (path.value(QStringLiteral("box")).toArray().size() != 2) {
          return Built::asking(QObject::tr("Drag a box over the part of the image to trace."));
        }
        cmd.insert(QStringLiteral("box"), path.value(QStringLiteral("box")));
      }
    } else if (isMode(s, "magnetic")) {
      const QJsonArray points = path.value(QStringLiteral("points")).toArray();
      if (points.size() < 2) {
        return Built::asking(points.isEmpty()
                                 ? QObject::tr("Click on an edge of the image where the path starts.")
                                 : QObject::tr("Click further along the edge; the path follows it."));
      }
      cmd.insert(QStringLiteral("points"), points);
      cmd.insert(QStringLiteral("closed"), path.value(QStringLiteral("closed")).toBool());
    } else if (isMode(s, "corridor")) {
      const QJsonArray line = path.value(QStringLiteral("corridor")).toArray();
      if (line.size() < 2) {
        return Built::asking(QObject::tr("Brush along the line of the image to trace."));
      }
      cmd.insert(QStringLiteral("corridor"), line);
      cmd.insert(QStringLiteral("brush_width"), brushWidth(*live, s));
    }
    addSettings(cmd, s);
    return Built::of(cmd);
  };
  def.sketchPreviewShown = [live](const QJsonObject& answer) {
    live->answer = answer;
    qDebug().noquote() << QStringLiteral("Preview Trace Image: %1").arg(logOf(answer));
  };
  def.note = [live](const CommandState&, const CommandContext& context) {
    return summaryOf(live->answer, context.lengthUnit());
  };
  def.describe = [live](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Traced %1 (%2): %3").arg(s.choice(key(kImage)), s.choice(key(kMode)), logOf(live->answer));
  };
  def.ended = [live](bool) {
    newPiece(*live);
    live->answer = {};
    live->pressed = false;
    live->stroke.clear();
    live->cursor.reset();
  };
  def.sketchPointer.event = [live, &c](const SketchPointerEvent& e, const CommandState& s, const Choose& choose) {
    return pointerEvent(live, c, e, s, choose);
  };
  def.sketchPointer.guides = [live](const CommandState& s) { return guidesOf(*live, s); };
  registry.add(def);
}

} // namespace

void registerTraceImageCommands(CommandRegistry& registry, sketch::SketchController& controller) {
  addTraceImage(registry, controller);
}

} // namespace mitcad
