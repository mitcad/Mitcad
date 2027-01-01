// SPDX-License-Identifier: MIT
// Insert SVG's placement (mitcad#5709, GitHub mitcad/Mitcad#1784;
// app/COMMANDS.md "Insert SVG placed by its corners"): once an SVG drawing
// is chosen (Insert SVG, File › Import, a drop), a panel places it before
// it is inserted. The drawing is drawn where it goes, on the plane of the
// new sketch or in the edited sketch, inside its box, with a handle at each
// corner of the box: a drag along the diagonal scales the drawing with its
// aspect ratio kept and the opposite corner where it was, Scale and Lower
// left at X and Y following, as typed values move it too; a square at the
// middle of the box moves it in the sketch plane (mitcad#5901, GitHub
// mitcad/Mitcad#1843), Lower left at X and Y following. Flip Horizontal,
// Flip Vertical and Angle orient it about its own lower left corner, the
// flips first (mitcad#8204, GitHub mitcad/Mitcad#2194). The drawing is
// drawn from the `svg_info` query's preview lines (core/sketch/src/svg.rs,
// preview_lines): nothing of it is added to a sketch before OK. OK inserts
// it as one undo step (a new sketch with it: `Insert logo.svg`), Cancel
// leaves the design as it was.
#include "../MainWindow.hpp"

#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QtLogging>
#include <QtMath>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../browser/DocumentSnapshot.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/IdleCall.hpp"
#include "InsertedOutlines.hpp"
#include "../framework/ModelShapes.hpp"
#include "../sketch/SketchController.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

// What the placement panel places (MainWindow::m_svgPlacement while it is
// open): the drawing, where it goes and what is drawn of it.
struct SvgPlacement {
  QString path; // the drawing's file, absolute
  QJsonObject info; // the svg_info query's answer
  QString sketch; // the edited sketch's uid; empty: a new sketch
  // A new sketch's planes (value, label), and what `selected` stands for.
  QVector<QPair<QString, QString>> planes;
  QJsonValue selectedPlane;
  QString selectedOccurrence;
  // A new sketch's frame on each plane in the design (origin, x, y; unit):
  // where a sketch.create on it puts the sketch's origin and axes.
  struct Frame {
    gp_Pnt origin;
    gp_Vec x;
    gp_Vec y;
  };
  QHash<QString, Frame> frames;
  // The drawing's box at scale 1 with its lower left at the origin (lower
  // left, upper right), and its preview lines there: at a scale k and a
  // Lower left a, a point q of them is at a + k R F q in the sketch, F the
  // flips and R the turn by the Angle (SvgPlaced).
  std::array<double, 4> box{0.0, 0.0, 0.0, 0.0};
  std::vector<std::vector<std::array<double, 2>>> preview;
  bool previewComplete = true;
  QString logged; // the last preview logged, logged again when it changes
};

namespace {

using namespace cmd;

const QString kPlaceId = QStringLiteral("insert.svg_place");

// The labels of the plane's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSvgPlaceChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Selected plane"),
    QT_TRANSLATE_NOOP("Choice", "XY plane"),
    QT_TRANSLATE_NOOP("Choice", "XZ plane"),
    QT_TRANSLATE_NOOP("Choice", "YZ plane"),
};

// The smallest Scale a corner's drag gives.
constexpr double kSmallestScale = 1e-6;

// A number for the log, without trailing zeros.
QString plain(double value) { return QString::number(value, 'g', 10); }

// A box corner at scale 1 (0 top left, 1 top right, 2 bottom right, 3
// bottom left, as Image Reference's corners).
std::array<double, 2> boxCorner(const SvgPlacement& placement, int corner) {
  const std::array<double, 4>& b = placement.box;
  switch (corner) {
  case 0:
    return {b[0], b[3]};
  case 1:
    return {b[2], b[3]};
  case 2:
    return {b[2], b[1]};
  default:
    return {b[0], b[1]};
  }
}

// Where the panel's values put the drawing: its scale, its orientation and
// its lower left, and how a sketch point (mm) lies in the design. The same
// placement as sketch.import_svg's (core/sketch/src/svg.rs, Placement): the
// drawing's own lower left corner, its point (0, 0), is always at x, y.
struct SvgPlaced {
  double scale = 1.0;
  double x = 0.0;
  double y = 0.0;
  double cosine = 1.0; // of the Angle
  double sine = 0.0;
  bool flipX = false;
  bool flipY = false;
  std::function<gp_Pnt(double, double)> place;
  // From the drawing's lower left to a point of the drawing at scale 1, as
  // it lies in the sketch at scale 1: flipped, then turned.
  std::array<double, 2> oriented(const std::array<double, 2>& q) const {
    const double u = flipX ? -q[0] : q[0];
    const double v = flipY ? -q[1] : q[1];
    return {cosine * u - sine * v, sine * u + cosine * v};
  }
  // The sketch point of a point of the drawing at scale 1.
  std::array<double, 2> at(const std::array<double, 2>& q) const {
    const std::array<double, 2> p = oriented(q);
    return {x + scale * p[0], y + scale * p[1]};
  }
  gp_Pnt design(const std::array<double, 2>& q) const {
    const std::array<double, 2> p = at(q);
    return place(p[0], p[1]);
  }
};

// The panel's Angle and flips into `at` (mitcad#8204).
void orient(SvgPlaced& at, const CommandState& state) {
  const double angle = state.value(QStringLiteral("angle"));
  at.cosine = std::cos(angle);
  at.sine = std::sin(angle);
  at.flipX = state.checked(QStringLiteral("flip_x"));
  at.flipY = state.checked(QStringLiteral("flip_y"));
}

// The orientation's fields for sketch.import_svg, those that change it.
void addOrientation(QJsonObject& import, const CommandState& state) {
  const double angle = state.value(QStringLiteral("angle"));
  if (angle != 0.0) {
    import.insert(QStringLiteral("angle"), angle);
  }
  for (const QString& flip : {QStringLiteral("flip_x"), QStringLiteral("flip_y")}) {
    if (state.checked(flip)) {
      import.insert(flip, true);
    }
  }
}

// The orientation at the end of a log line: ", angle 90, flip horizontal";
// nothing for a drawing as it is.
QString orientationLogged(const CommandState& state) {
  QString text;
  const double angle = state.value(QStringLiteral("angle"));
  if (angle != 0.0) {
    text += QStringLiteral(", angle ") + plain(qRadiansToDegrees(angle));
  }
  if (state.checked(QStringLiteral("flip_x"))) {
    text += QStringLiteral(", flip horizontal");
  }
  if (state.checked(QStringLiteral("flip_y"))) {
    text += QStringLiteral(", flip vertical");
  }
  return text;
}

// The frame of a new sketch on `plane` in the design: the frame the model
// places an image reference on that plane by (image_reference_outline, as
// Image Reference's handles read it), which is the plane's own frame, the
// frame sketch.create gives a sketch on it. An origin plane is placed where
// the active component's origin is drawn.
std::optional<SvgPlacement::Frame> newSketchFrame(const QJsonValue& plane, const QString& occurrence,
                                                  const gp_Trsf& originPlacement, const CommandContext& context) {
  QJsonObject outline{{QStringLiteral("query"), QStringLiteral("image_reference_outline")},
                      {QStringLiteral("plane"), plane},
                      {QStringLiteral("pixels"), QJsonArray{2, 2}},
                      {QStringLiteral("center"), QJsonArray{0.0, 0.0}},
                      {QStringLiteral("angle"), 0.0},
                      {QStringLiteral("flip"), false},
                      {QStringLiteral("width"), 2.0}};
  if (!occurrence.isEmpty()) {
    outline.insert(QStringLiteral("occurrence"), occurrence);
  }
  QJsonArray corners;
  try {
    corners = context.queryObject(outline).value(QStringLiteral("corners")).toArray();
  } catch (const std::exception&) {
    return std::nullopt;
  }
  if (corners.size() != 4) {
    return std::nullopt;
  }
  // Top left at -x +y, top right at +x +y, bottom right at +x -y.
  const gp_Pnt topLeft = pointOf(corners.at(0));
  const gp_Pnt topRight = pointOf(corners.at(1));
  const gp_Pnt bottomRight = pointOf(corners.at(2));
  const gp_Pnt bottomLeft = pointOf(corners.at(3));
  SvgPlacement::Frame frame;
  frame.origin = gp_Pnt((topLeft.XYZ() + bottomRight.XYZ()) / 2.0);
  frame.x = gp_Vec(topLeft, topRight) / 2.0;
  frame.y = gp_Vec(bottomLeft, topLeft) / 2.0;
  if (frame.x.Magnitude() < 1e-9 || frame.y.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  const bool originPlane = plane.isString() && QStringList{QStringLiteral("xy"), QStringLiteral("xz"),
                                                           QStringLiteral("yz")}.contains(plane.toString());
  if (originPlane) {
    frame.origin.Transform(originPlacement);
    frame.x.Transform(originPlacement);
    frame.y.Transform(originPlacement);
  }
  return frame;
}

// The square at the middle of the drawing's box (mitcad#5901): a plane
// handle on Lower left at X with Lower left at Y its partner, `direction`
// and `reference` the sketch's x and y axes in the design at the middle,
// its point (origin + X along x + Y along y) the middle, so that it goes
// along with the drawing and a drag moves the drawing under the pointer.
// It steps by the zoom's step for the drawing's size. None for a drawing
// without an extent or where the sketch's axes cannot be read.
std::optional<Manipulator> svgMiddleHandle(const SvgPlacement& placement, const SvgPlaced& at) {
  const std::array<double, 4>& b = placement.box;
  const double size = std::hypot(b[2] - b[0], b[3] - b[1]) * at.scale;
  if (!(size > 1e-9) || !at.place) {
    return std::nullopt;
  }
  const std::array<double, 2> middle = at.at({(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0});
  const gp_Pnt centre = at.place(middle[0], middle[1]);
  // The axes by a step of a thousandth of the drawing's size along each:
  // exact on a plane, the surface's tangents on a curved face's sketch.
  const double step = size * 1e-3;
  const gp_Vec along(centre, at.place(middle[0] + step, middle[1]));
  const gp_Vec across(centre, at.place(middle[0], middle[1] + step));
  if (along.Magnitude() < step * 1e-6 || across.Magnitude() < step * 1e-6 ||
      along.Crossed(across).Magnitude() < 1e-6 * along.Magnitude() * across.Magnitude()) {
    return std::nullopt;
  }
  Manipulator handle;
  handle.kind = Manipulator::Kind::Plane;
  handle.direction = gp_Dir(along);
  handle.reference = gp_Dir(across);
  handle.origin = centre.Translated(gp_Vec(handle.direction) * -at.x + gp_Vec(handle.reference) * -at.y);
  handle.partner = QStringLiteral("y");
  handle.partnerValue = at.y;
  // Named, so that a drag keeps it where the middle's frame moves a little
  // (the panel's rounding, a curved face's tangents; ManipulatorOverlay::
  // setHandles).
  handle.element = 0;
  handle.scale = size;
  return handle;
}

} // namespace

CommandDef MainWindow::svgPlacementCommand() {
  CommandDef def;
  def.id = kPlaceId;
  def.name = tr("Insert SVG");
  def.icon = QStringLiteral("insert-svg");
  def.tooltip = tr("Places the chosen SVG drawing by its corners, then inserts it");
  def.keywords = {QStringLiteral("svg"), QStringLiteral("logo")};
  // Opened by Insert SVG and File › Import once the file is chosen, in
  // the model and in an open sketch, which stays open.
  def.hiddenInUi = true;
  def.mode = CommandDef::Mode::Any;
  // The new sketch it goes into is named in the panel (mitcad#6699); in an
  // open sketch the Sketch Palette names it.
  def.makesFeature = QStringLiteral("sketch");
  def.makesOneFeature = [this](const CommandState&) { return m_svgPlacement && m_svgPlacement->sketch.isEmpty(); };
  // Where the values put the drawing; none while one is not a number.
  const auto placed = [this](const CommandState& state) -> std::optional<SvgPlaced> {
    if (!m_svgPlacement) {
      return std::nullopt;
    }
    SvgPlaced at;
    at.scale = state.value(QStringLiteral("scale"));
    at.x = state.value(QStringLiteral("x"));
    at.y = state.value(QStringLiteral("y"));
    orient(at, state);
    if (!(std::isfinite(at.scale) && at.scale > 0.0) || !std::isfinite(at.x) || !std::isfinite(at.y) ||
        !std::isfinite(at.cosine)) {
      return std::nullopt;
    }
    if (!m_svgPlacement->sketch.isEmpty()) {
      // In the edited sketch: as sketch mode places its points (on a curved
      // face's sketch too).
      if (m_sketch == nullptr || !m_sketch->isActive() || m_sketch->uid() != m_svgPlacement->sketch) {
        return std::nullopt;
      }
      const sketch::SketchController* controller = m_sketch;
      at.place = [controller](double u, double v) { return controller->model().place(sketch::V2{u, v}); };
      return at;
    }
    const auto frame = m_svgPlacement->frames.constFind(state.choice(QStringLiteral("plane")));
    if (frame == m_svgPlacement->frames.cend()) {
      return std::nullopt;
    }
    const SvgPlacement::Frame axes = frame.value();
    at.place = [axes](double u, double v) { return axes.origin.Translated(axes.x * u + axes.y * v); };
    return at;
  };
  const auto noAction = [](int, const CommandState&, const CommandContext&) {};
  def.inputs = {
      noteInput(
          QStringLiteral("file"),
          [this](const CommandState&) {
            InputNote note;
            if (m_svgPlacement) {
              const QString name = QFileInfo(m_svgPlacement->path).fileName();
              note.text = m_svgPlacement->sketch.isEmpty() ? tr("%1 goes into a new sketch.").arg(name)
                                                           : tr("%1 goes into the edited sketch.").arg(name);
            }
            return note;
          },
          noAction),
      choiceInput(QStringLiteral("plane"), tr("Plane"),
                  {{QStringLiteral("selected"), QStringLiteral("Selected plane")},
                   {QStringLiteral("xy"), QStringLiteral("XY plane")},
                   {QStringLiteral("xz"), QStringLiteral("XZ plane")},
                   {QStringLiteral("yz"), QStringLiteral("YZ plane")}},
                  QStringLiteral("xy"))
          .withChoices([this](const CommandState&) {
            return m_svgPlacement ? m_svgPlacement->planes : QVector<QPair<QString, QString>>();
          })
          .withVisible([this](const CommandState&) { return m_svgPlacement && m_svgPlacement->sketch.isEmpty(); })
          .withTooltip(tr("The plane of the new sketch the drawing goes into")),
      // A handle at each corner of the drawing's box (element: top left,
      // top right, bottom right, bottom left): an arrow from the opposite
      // corner along the diagonal, its knob at the corner, so that a drag
      // scales the drawing with its aspect ratio kept.
      valueInput(QStringLiteral("scale"), tr("Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(tr("Millimeters in the sketch per millimeter of the drawing; a corner's handle drags it"))
          .withManipulators([this, placed](const CommandState& state, const CommandContext&) {
            std::vector<Manipulator> handles;
            const std::optional<SvgPlaced> at = placed(state);
            if (!at) {
              return handles;
            }
            // None for a drawing without an extent.
            const SvgPlacement& placement = *m_svgPlacement;
            if (!(std::hypot(placement.box[2] - placement.box[0], placement.box[3] - placement.box[1]) > 1e-9)) {
              return handles;
            }
            for (int corner = 0; corner < 4; ++corner) {
              const gp_Pnt opposite = at->design(boxCorner(placement, (corner + 2) % 4));
              const gp_Vec diagonal(opposite, at->design(boxCorner(placement, corner)));
              if (diagonal.Magnitude() < 1e-9) {
                continue;
              }
              Manipulator handle = arrow(opposite, gp_Dir(diagonal));
              handle.element = corner;
              // The knob at the corner: millimetres along the diagonal per
              // unit of the scale.
              handle.factor = diagonal.Magnitude() / at->scale;
              handle.minimum = kSmallestScale;
              handle.scale = at->scale;
              handle.valueScale = false;
              handle.valueBox = true;
              handle.boxAtTip = true;
              handle.quiet = true;
              handles.push_back(handle);
            }
            return handles;
          })
          // The opposite corner stays where it was when the drag began:
          // Lower left moves by the opposite corner's point of the drawing,
          // flipped and turned as the drawing is, times the change of the
          // scale.
          .withHandleDrag([this](int corner, const CommandState& atStart, CommandState& state,
                                 const CommandContext& context) {
            const double before = atStart.value(QStringLiteral("scale"));
            const double now = state.value(QStringLiteral("scale"));
            if (!m_svgPlacement || corner < 0 || corner > 3 || !std::isfinite(before) || !std::isfinite(now)) {
              return;
            }
            SvgPlaced start;
            orient(start, atStart);
            const std::array<double, 2> kept = start.oriented(boxCorner(*m_svgPlacement, (corner + 2) % 4));
            const double x = atStart.value(QStringLiteral("x")) + (before - now) * kept[0];
            const double y = atStart.value(QStringLiteral("y")) + (before - now) * kept[1];
            if (!std::isfinite(x) || !std::isfinite(y)) {
              return;
            }
            state.setText(QStringLiteral("x"), lengthText(x, context));
            state.setValue(QStringLiteral("x"), x);
            state.setText(QStringLiteral("y"), lengthText(y, context));
            state.setValue(QStringLiteral("y"), y);
          }),
      // A square at the middle of the drawing's box (mitcad#5901, GitHub
      // mitcad/Mitcad#1843): a drag moves the drawing in the sketch plane
      // under the pointer, Lower left at X and Y at once, Scale and the
      // corners' handles as they are.
      valueInput(QStringLiteral("x"), tr("Lower left at X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(
              tr("The drawing's lower left corner along the sketch's x axis; the square at its middle drags it"))
          .withManipulators([this, placed](const CommandState& state, const CommandContext&) {
            std::vector<Manipulator> handles;
            const std::optional<SvgPlaced> at = placed(state);
            if (!at) {
              return handles;
            }
            const std::optional<Manipulator> handle = svgMiddleHandle(*m_svgPlacement, *at);
            if (handle) {
              handles.push_back(*handle);
            }
            return handles;
          }),
      valueInput(QStringLiteral("y"), tr("Lower left at Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(
              tr("The drawing's lower left corner along the sketch's y axis; the square at its middle drags it")),
      // The orientation (mitcad#8204, GitHub mitcad/Mitcad#2194): the flips
      // in the drawing's own directions, then the turn, all about its lower
      // left corner, which stays at Lower left at X and Y.
      valueInput(QStringLiteral("angle"), tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(tr("Turns the drawing about its own lower left corner after the flips, "
                          "counter-clockwise")),
      checkInput(QStringLiteral("flip_x"), tr("Flip Horizontal"))
          .withTooltip(tr("Mirrors the drawing left to right about its own lower left corner, before the Angle")),
      checkInput(QStringLiteral("flip_y"), tr("Flip Vertical"))
          .withTooltip(tr("Mirrors the drawing top to bottom about its own lower left corner, before the Angle")),
      checkInput(QStringLiteral("bands"), tr("Stroked paths as bands of their stroke width"))
          .withEnabled([this](const CommandState&) {
            return m_svgPlacement && m_svgPlacement->info.value(QStringLiteral("stroked")).toInt() > 0;
          })
          .withTooltip(tr("A stroked path becomes the outline of its stroke, a region to extrude; "
                          "otherwise its middle line")),
      noteInput(
          QStringLiteral("size"),
          [this](const CommandState& state) {
            InputNote note;
            const double scale = state.value(QStringLiteral("scale"));
            if (m_svgPlacement && std::isfinite(scale) && scale > 0.0) {
              const QJsonArray drawn = m_svgPlacement->info.value(QStringLiteral("size")).toArray();
              note.text = tr("%1 × %2 mm")
                              .arg(drawn.at(0).toDouble() * scale, 0, 'g', 6)
                              .arg(drawn.at(1).toDouble() * scale, 0, 'g', 6);
            }
            return note;
          },
          noAction, tr("Size")),
      noteInput(
          QStringLiteral("contents"),
          [this](const CommandState&) {
            InputNote note;
            if (m_svgPlacement) {
              const QJsonObject& info = m_svgPlacement->info;
              note.text = tr("%1 filled shapes, %2 stroked, %3 texts")
                              .arg(info.value(QStringLiteral("filled")).toInt())
                              .arg(info.value(QStringLiteral("stroked")).toInt())
                              .arg(info.value(QStringLiteral("texts")).toInt());
              if (!m_svgPlacement->previewComplete) {
                note.text += QLatin1Char(' ') + tr("(too large to draw whole while it is placed)");
              }
            }
            return note;
          },
          noAction, tr("Contents")),
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    if (!m_svgPlacement) {
      return;
    }
    if (!m_svgPlacement->planes.isEmpty()) {
      state.setChoice(QStringLiteral("plane"), m_svgPlacement->planes.first().first);
    }
    // The log keeps its own form of the size, whatever the panel says.
    const QJsonObject& info = m_svgPlacement->info;
    const QJsonArray drawn = info.value(QStringLiteral("size")).toArray();
    qDebug().noquote() << QStringLiteral("Insert SVG panel opened: %1 x %2 mm, %3 filled, %4 stroked, %5 texts, "
                                         "%6 preview lines%7")
                              .arg(drawn.at(0).toDouble(), 0, 'g', 6)
                              .arg(drawn.at(1).toDouble(), 0, 'g', 6)
                              .arg(info.value(QStringLiteral("filled")).toInt())
                              .arg(info.value(QStringLiteral("stroked")).toInt())
                              .arg(info.value(QStringLiteral("texts")).toInt())
                              .arg(static_cast<qulonglong>(m_svgPlacement->preview.size()))
                              .arg(m_svgPlacement->sketch.isEmpty() ? QStringLiteral(", into a new sketch")
                                                                    : QStringLiteral(", into the edited sketch"));
  };
  def.ended = [this](bool committed) {
    if (!committed && m_svgPlacement) {
      qDebug().noquote() << QStringLiteral("Insert SVG cancelled: %1 not inserted")
                                .arg(logname::file(QFileInfo(m_svgPlacement->path).fileName()));
    }
    m_svgPlacement.reset();
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    if (!m_svgPlacement) {
      return Built::failure(tr("Choose the drawing again: it is not open any more."));
    }
    const double scale = state.value(QStringLiteral("scale"));
    if (!(std::isfinite(scale) && scale > 0.0)) {
      return Built::failure(tr("Scale: a number greater than zero."), QStringLiteral("scale"));
    }
    const double x = state.value(QStringLiteral("x"));
    const double y = state.value(QStringLiteral("y"));
    if (!std::isfinite(x) || !std::isfinite(y)) {
      return Built::failure(tr("Lower left: check the values."),
                            std::isfinite(x) ? QStringLiteral("y") : QStringLiteral("x"));
    }
    if (!std::isfinite(state.value(QStringLiteral("angle")))) {
      return Built::failure(tr("The angle must be a number."), QStringLiteral("angle"));
    }
    if (m_svgPlacement->sketch.isEmpty() &&
        !m_svgPlacement->frames.contains(state.choice(QStringLiteral("plane")))) {
      return Built::failure(tr("The chosen plane is not there: choose another one."), QStringLiteral("plane"));
    }
    QJsonObject import{{QStringLiteral("cmd"), QStringLiteral("sketch.import_svg")},
                       {QStringLiteral("path"), m_svgPlacement->path},
                       {QStringLiteral("scale"), scale},
                       {QStringLiteral("at"), QJsonArray{x, y}},
                       {QStringLiteral("stroke_outline"), state.checked(QStringLiteral("bands"))}};
    addOrientation(import, state);
    return Built::of(import);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return insertPlacedSvg(state); };
  // The drawing where it goes while the panel is open: its box and its
  // preview lines (nothing added to a sketch), asked again with the
  // handles after each change of the values.
  def.viewLines = [this, placed](const CommandState& state, const CommandContext&) {
    std::vector<std::vector<gp_Pnt>> lines;
    const std::optional<SvgPlaced> at = placed(state);
    if (!at) {
      return lines;
    }
    SvgPlacement& placement = *m_svgPlacement;
    std::vector<gp_Pnt> box;
    for (int i = 0; i <= 4; ++i) {
      box.push_back(at->design(boxCorner(placement, i % 4)));
    }
    lines.push_back(std::move(box));
    for (const std::vector<std::array<double, 2>>& line : placement.preview) {
      std::vector<gp_Pnt> drawn;
      drawn.reserve(line.size());
      for (const std::array<double, 2>& q : line) {
        drawn.push_back(at->design(q));
      }
      lines.push_back(std::move(drawn));
    }
    // For UI tests: where the drawing is in the sketch, once per change.
    // The size as the model gives it (its viewport's size times the scale).
    const QJsonArray size = placement.info.value(QStringLiteral("size")).toArray();
    const std::array<double, 2> upper = at->at(boxCorner(placement, 1));
    const QString logged = QStringLiteral("Insert SVG preview: scale %1, lower left at (%2, %3), %4 x %5 mm, "
                                          "upper right at (%6, %7)")
                               .arg(plain(at->scale), plain(at->x), plain(at->y),
                                    plain(size.at(0).toDouble() * at->scale), plain(size.at(1).toDouble() * at->scale),
                                    plain(upper[0]), plain(upper[1])) +
                           orientationLogged(state);
    if (logged != placement.logged) {
      placement.logged = logged;
      qDebug().noquote() << logged;
    }
    return lines;
  };
  def.describe = [this](const CommandState&, const CommandContext&) {
    return QStringLiteral("Inserted SVG drawing %1")
        .arg(m_svgPlacement ? QFileInfo(m_svgPlacement->path).fileName() : QString());
  };
  return def;
}

bool MainWindow::startSvgPlacement(const QString& file, const QJsonObject& info, const QString& sketch,
                                   const QVector<QPair<QString, QString>>& planes, const QJsonValue& selectedPlane,
                                   const QString& selectedOccurrence, QString* error) {
  if (m_mode != Mode::Idle && m_mode != Mode::Sketch) {
    *error = tr("Finish the open command first, then insert the drawing.");
    return false;
  }
  const CommandDef* def = m_registry->find(kPlaceId);
  if (def == nullptr) {
    *error = tr("The drawing cannot be placed here.");
    return false;
  }
  auto placement = std::make_shared<SvgPlacement>();
  placement->path = file;
  placement->info = info;
  placement->sketch = sketch;
  placement->planes = planes;
  placement->selectedPlane = selectedPlane;
  placement->selectedOccurrence = selectedOccurrence;
  const QJsonArray box = info.value(QStringLiteral("box")).toArray();
  const QJsonArray lower = box.at(0).toArray();
  const QJsonArray upper = box.at(1).toArray();
  placement->box = {lower.at(0).toDouble(), lower.at(1).toDouble(), upper.at(0).toDouble(), upper.at(1).toDouble()};
  if (box.size() != 2) {
    // A drawing read before its box was given: its size from the origin.
    const QJsonArray size = info.value(QStringLiteral("size")).toArray();
    placement->box = {0.0, 0.0, size.at(0).toDouble(), size.at(1).toDouble()};
  }
  for (const QJsonValue& value : info.value(QStringLiteral("preview")).toArray()) {
    std::vector<std::array<double, 2>> line;
    for (const QJsonValue& point : value.toArray()) {
      const QJsonArray xy = point.toArray();
      line.push_back({xy.at(0).toDouble(), xy.at(1).toDouble()});
    }
    if (line.size() >= 2) {
      placement->preview.push_back(std::move(line));
    }
  }
  placement->previewComplete = info.value(QStringLiteral("preview_complete")).toBool(true);
  if (sketch.isEmpty()) {
    // The frame of a new sketch on each plane offered.
    const gp_Trsf originPlacement = placementOf(originOccurrence()).Transformation();
    for (const auto& [value, label] : planes) {
      const bool selected = value == QStringLiteral("selected");
      const QJsonValue plane = selected ? selectedPlane : QJsonValue(value);
      const std::optional<SvgPlacement::Frame> frame =
          newSketchFrame(plane, selected ? selectedOccurrence : QString(), originPlacement, *this);
      if (frame) {
        placement->frames.insert(value, *frame);
      } else {
        qDebug().noquote() << QStringLiteral("Insert SVG: no frame on %1, not drawn there").arg(label);
      }
    }
  }
  m_svgPlacement = placement;
  startFeatureCommand(*def, QString(), QJsonObject());
  if (!(m_session && m_session->def().id == kPlaceId)) {
    m_svgPlacement.reset();
    *error = QString(); // the start said why
    return false;
  }
  return true;
}

bool MainWindow::insertPlacedSvg(const CommandState& state) {
  if (!m_svgPlacement) {
    return false;
  }
  const SvgPlacement placement = *m_svgPlacement;
  const QString name = QFileInfo(placement.path).fileName();
  const double scale = state.value(QStringLiteral("scale"));
  const double x = state.value(QStringLiteral("x"));
  const double y = state.value(QStringLiteral("y"));
  const bool bands = state.checked(QStringLiteral("bands"));
  qDebug().noquote() << QStringLiteral("Insert SVG: scale %1, lower left at (%2, %3), bands %4")
                                .arg(plain(scale), plain(x), plain(y),
                                     bands ? QStringLiteral("on") : QStringLiteral("off")) +
                            orientationLogged(state);
  QJsonObject import{{QStringLiteral("cmd"), QStringLiteral("sketch.import_svg")},
                     {QStringLiteral("path"), placement.path},
                     {QStringLiteral("scale"), scale},
                     {QStringLiteral("stroke_outline"), bands}};
  if (x != 0.0 || y != 0.0) {
    import.insert(QStringLiteral("at"), QJsonArray{x, y});
  }
  addOrientation(import, state);
  // What came in, as Insert SVG has always logged it (mitcad#473), and its
  // size (the preview's form of the numbers).
  const auto report = [this, &name](const QJsonObject& result, const QString& uid) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    const QJsonArray size = result.value(QStringLiteral("size")).toArray();
    qInfo().noquote() << QStringLiteral("Inserted %1 into %2: %3 curves, %4 points, %5 texts, %6 profiles, "
                                        "%7 warnings, %8 filled, %9 bands")
                                 .arg(logname::file(name), feature != nullptr ? feature->name : uid)
                                 .arg(result.value(QStringLiteral("curves")).toInt())
                                 .arg(result.value(QStringLiteral("points")).toInt())
                                 .arg(result.value(QStringLiteral("text_count")).toInt())
                                 .arg(result.value(QStringLiteral("region_count")).toInt())
                                 .arg(result.value(QStringLiteral("warnings")).toArray().size())
                                 .arg(result.value(QStringLiteral("filled")).toArray().size())
                                 .arg(result.value(QStringLiteral("bands")).toInt()) +
                             QStringLiteral(", %1 x %2 mm")
                                 .arg(plain(size.at(0).toDouble()), plain(size.at(1).toDouble()));
  };
  // Into the edited sketch: one edit of it.
  if (!placement.sketch.isEmpty()) {
    import.insert(QStringLiteral("sketch"), placement.sketch);
    QJsonObject result;
    if (!runCommand(import, &result)) {
      return false; // refused: shown, the panel stays
    }
    refreshScene();
    report(result, placement.sketch);
    // Outlines the drawing leaves open (mitcad#5835, mitcad#5917): Clean
    // Up… offered, as after Insert DXF.
    logInsertedOutlines(placement.path, result);
    if (const int open = insertedOpenOutlines(result); open > 0) {
      showHint(tr("Inserted %1: %n of its outline(s) do not close. Clean Up… in the Modify group joins their "
                  "ends and checks the sketch.",
                  nullptr, open)
                   .arg(name));
    }
    return true;
  }
  // A new sketch on the chosen plane with the drawing, one undo step.
  const QString chosen = state.choice(QStringLiteral("plane"));
  const bool selected = chosen == QStringLiteral("selected");
  const QJsonValue plane = selected ? placement.selectedPlane : QJsonValue(chosen);
  QJsonObject fields{{QStringLiteral("plane"), plane}};
  const bool originPlane = plane.isString() && QStringList{QStringLiteral("xy"), QStringLiteral("xz"),
                                                           QStringLiteral("yz")}.contains(plane.toString());
  if (selected && !originPlane) {
    fields.insert(QStringLiteral("occurrence"), placement.selectedOccurrence);
  }
  fields.insert(QStringLiteral("cmd"), QStringLiteral("sketch.create"));
  const UndoSteps steps = undoSteps();
  QJsonObject created;
  if (!runCommand(fields, &created)) {
    return false;
  }
  const QString sketch = created.value(QStringLiteral("uid")).toString();
  import.insert(QStringLiteral("sketch"), sketch);
  QJsonObject result;
  if (!runCommand(import, &result)) {
    // The refusal shown, the panel stays; the sketch taken back as if never
    // made: no sketch left, nothing to redo.
    takeBack(steps);
    refreshScene();
    return false;
  }
  steps.merge(tr("Insert %1").arg(name), true);
  refreshScene();
  report(result, sketch);
  logInsertedOutlines(placement.path, result);
  const int open = insertedOpenOutlines(result);
  // Once the panel has closed: the regions the drawing fills selected for
  // Extrude (mitcad#473), and the view fitted to what came in; Clean Up…
  // offered for the outlines the drawing leaves open (mitcad#5835,
  // mitcad#5917).
  const QJsonArray filled = result.value(QStringLiteral("filled")).toArray();
  afterEventWhenIdle(*this, this, [this, filled, sketch, name, open] {
    if (m_mode != Mode::Idle) {
      return;
    }
    if (!filled.isEmpty()) {
      Selection profiles;
      for (const QJsonValue& key : filled) {
        profiles.append({SelectKind::Profile, sketch, key.toString(), QStringLiteral("plane")});
      }
      setSelection(profiles);
      showHint(insertedRegionsHint(*m_registry, name));
    } else {
      showHint(insertedSketchHint(*m_registry, name));
    }
    if (open > 0) {
      showHint(tr("Inserted %1: %n of its outline(s) do not close. Edit the sketch and use Clean Up… in its Modify "
                  "group to join their ends.",
                  nullptr, open)
                   .arg(name));
    }
    m_viewer->fitAll();
  });
  return true;
}

} // namespace mitcad
