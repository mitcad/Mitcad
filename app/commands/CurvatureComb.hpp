// SPDX-License-Identifier: MIT
#pragma once

// Curvature Comb (mitcad#2520, app/COMMANDS.md "Curvature Comb"): the
// curvature_comb query for picked sketch curves and edges, or for the
// curves sketch mode reads, and its answer as what the view draws: each
// curve's teeth (from the curve to the tip), the envelope through the tips
// and the inflection points. Inspect > Curvature Comb draws it over the
// design; the open sketch over itself (a kept analysis' combs, mitcad#5804).
// Plain Qt Core: read by the unit test curvature_comb.

#include <array>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

using CombPoint = std::array<double, 3>;

// The comb's settings: teeth per curve and the size of the longest tooth
// (1: a quarter of the curves' size). Inspect > Curvature Comb keeps them
// (QSettings curvatureComb/teeth and curvatureComb/size) and sketch mode
// draws with them.
struct CurvatureCombSettings {
  static constexpr int kDefaultTeeth = 50;
  static constexpr int kMinTeeth = 2;
  static constexpr int kMaxTeeth = 1000;
  int teeth = kDefaultTeeth;
  double size = 1.0;

  static CurvatureCombSettings load();
  void save() const;
  // Teeth and size within their ranges (2 to 1000 teeth, a size above 0).
  bool valid() const;
};

// The place Read Radius reads (mitcad#3636): the query's item it is on
// and the point clicked, in that item's component's coordinates (a pick's
// `at`).
struct CombRead {
  int item = 0;
  CombPoint at{};
};

// The curvature_comb query (core/model-api/src/reference/construction-measure.md "Curvature
// Comb"): `items` as the query takes them; without `scale` the longest
// tooth is `size` times a quarter of the curves' size. mitcad#3636: with a
// radius `limit` (mm, more than 0) the portions under it; with `read` the
// radius at that place.
QJsonObject curvatureCombQuery(const QJsonArray& items, const CurvatureCombSettings& settings,
                               std::optional<double> scale = std::nullopt, bool inSketch = false,
                               std::optional<double> limit = std::nullopt,
                               const std::optional<CombRead>& read = std::nullopt);

// The query's answer as it is drawn.
struct CurvatureCombDrawing {
  struct Curve {
    int item = -1; // the query's item it combs
    std::vector<CombPoint> points; // where the teeth stand on the curve
    std::vector<CombPoint> tips;   // their free ends, in the same order
    // Each tooth's radius under the radius limit (mitcad#3636), in the
    // same order; all false without a limit.
    std::vector<bool> under;
    bool closed = false;           // the envelope runs on from the last tip to the first
  };
  // A curve's tightest bend (mitcad#3636): its point and radius (mm), and
  // whether it is the smallest of all (to the model's ties).
  struct Marker {
    int item = -1;
    CombPoint point{};
    double radius = 0.0;
    bool smallest = false;
  };
  // A portion of a curve whose radius is under the limit (mitcad#3636):
  // points along it.
  struct Portion {
    int item = -1;
    std::vector<CombPoint> points;
  };
  // The radius read at a place (mitcad#3636, Read Radius).
  struct Reading {
    enum class State { None, Bent, Straight, Undefined };
    State state = State::None;
    CombPoint point{};
    double radius = 0.0;   // Bent only
    CombPoint center{};    // the osculating circle's centre (Bent)
    CombPoint axis{};      // its plane's normal (Bent)
    QString error;         // why it could not be read
  };
  std::vector<Curve> curves; // the combed curves (a straight one has none)
  std::vector<CombPoint> inflections;
  std::vector<Marker> markers;   // one per bent curve
  std::vector<Portion> portions; // with a limit
  Reading reading;
  QStringList errors; // an item the model could not comb, with why
  int answered = 0;   // the curves the model answered, straight ones too
  int straight = 0;
  double scale = 0.0;
  double minRadius = 0.0; // the smallest radius of curvature; 0: none
  double limit = 0.0;     // the radius limit asked for (mm); 0: none
  int teeth = 0;          // per curve

  bool empty() const { return curves.empty() && inflections.empty(); }
  // The teeth drawn, each from the curve to its tip (zero-length ones,
  // where a curve is straight, left out).
  std::vector<std::pair<CombPoint, CombPoint>> teethLines() const;
  // The teeth under the radius limit alone (mitcad#3636), drawn again in
  // the under-limit color.
  std::vector<std::pair<CombPoint, CombPoint>> underTeethLines() const;
  // The envelope's pieces, tip to tip along each curve.
  std::vector<std::pair<CombPoint, CombPoint>> envelopeLines() const;
  // The pieces of the portions under the limit, point to point.
  std::vector<std::pair<CombPoint, CombPoint>> portionLines() const;
  // The places of the smallest radius: its markers' points.
  std::vector<CombPoint> smallestPoints() const;
};

CurvatureCombDrawing curvatureCombDrawing(const QJsonObject& answer);

// For the log and the UI tests: "2 curve(s) (1 straight), 50 teeth each,
// 1 inflection(s) at (15, 0, 0), minimum radius 8 mm, scale 40" (mm,
// numbers to 0.1 mm); "no curve" when none was answered; an item's error
// after a semicolon. mitcad#3636 adds, when the answer has them, ",
// tightest 8 mm at (x, y, z), …" (each curve's marker, a star after the
// smallest), ", 2 portion(s) under 5 mm" with a limit and ", read 12.5 mm
// at (x, y, z)" (or "read infinite radius", "read undefined").
QString curvatureCombLog(const CurvatureCombDrawing& drawing);

// A sketch's comb settings beside its Curvature Comb check box
// (mitcad#3636, the Sketch Palette and the 3D Sketch Palette): Density as
// a whole number from 2 to 1000, Scale a positive number; false (leaving
// `settings` as it is) for anything else.
bool curvatureCombSettingsFrom(const QString& density, const QString& scale, CurvatureCombSettings& settings);

// A kept Curvature Comb analysis' curves in the open sketch (mitcad#5804):
// the sketch draws their combs itself (SketchController and
// Sketch3dController, setKeptCurvatureComb), read again at each step of a
// drag, with the analysis' own Density, Scale and Radius Limit; the
// analysis' other curves stay in the view's overlay. Empty: none.
struct SketchCurvatureComb {
  QString name;       // the analysis' name, for the log
  QString sketch;     // the open sketch's uid
  QStringList curves; // its curves' ids, in the analysis' order
  CurvatureCombSettings settings;
  double limit = 0.0; // mm; 0: none

  bool empty() const { return curves.isEmpty(); }
  bool operator==(const SketchCurvatureComb& other) const {
    return name == other.name && sketch == other.sketch && curves == other.curves &&
           settings.teeth == other.settings.teeth && settings.size == other.settings.size && limit == other.limit;
  }
  bool operator!=(const SketchCurvatureComb& other) const { return !(*this == other); }
};

} // namespace mitcad
