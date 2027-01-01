// SPDX-License-Identifier: MIT
// Simulation results in the 3D view (mitcad#1335, app/COMMANDS.md "The
// Simulate workspace"): the outside of a study's results mesh as the
// `simulation_field` query gives it (points moved by the displacement
// times the scale, a value per point, triangles), the colour scale from
// the lowest value to the highest, and the log lines the UI tests read.
// Plain Qt: the overlay that draws it is view/SimulationResultsOverlay.cpp.
#pragma once

#include <memory>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "FlowScene.hpp"
#include "InfillResults.hpp"
#include "SimulationGlyphs.hpp"

namespace mitcad::simulate {

struct AirflowPicture; // AirflowResults.hpp (mitcad#6076)

// A marker in the results view (mitcad#3352): the place of the lowest or
// highest value shown, or of the lowest or highest one that is not (inside
// the bodies, or cut away by a section), or one of the worst elements of Show
// Mesh with its quality (the radius ratio).
struct ResultsMarker {
  enum class Kind { Lowest, Highest, HiddenLowest, HiddenHighest, Worst };
  Kind kind = Kind::Lowest;
  float x = 0.0f;
  float y = 0.0f;
  float z = 0.0f;
  double value = 0.0; // a hidden one's value, a worst element's radius ratio
};

// A probe of the study labeled in the results view (mitcad#3881): its
// name, where it is drawn (moved with the deformed shape) and the shown
// quantity's value there; none outside the bodies.
struct ResultsProbe {
  QString name;
  float x = 0.0f;
  float y = 0.0f;
  float z = 0.0f;
  double value = 0.0;
  bool hasValue = false;
  // Inside a body, but never at the asked temperature (mitcad#6152, Time to
  // reach a temperature): no value either.
  bool notReached = false;
  // Inside a body whose value is not known there (a body without a yield
  // strength has no safety factor).
  bool unknown = false;
};

// An iso-surface of the shown quantity (mitcad#5178): its value and its
// triangles, nine floats each (three points), drawn in the value's color.
struct ResultsIso {
  double value = 0.0;
  std::vector<float> points;
};

// The colors the results are drawn in (mitcad#6728, Results' Palette):
// blue through teal to violet (the default), green through yellow and orange
// to red (Traffic Palette), a thermal camera's dark to bright, blue through
// cyan, green and yellow to red (Rainbow Palette), or purple through teal and
// green to yellow (Purple to Yellow Palette; mitcad#7830).
enum class ColorScale { BlueToViolet, GreenToRed, Thermal, Rainbow, Viridis };

// A palette's key ("blue_to_violet", "green_to_red", "thermal", "rainbow",
// "viridis"), the palette of a key (the default for any other text), and its
// name as the panel and a report's caption write it, in the user's language.
QString colorScaleKey(ColorScale scale);
ColorScale colorScaleOf(const QString& key);
QString colorScaleName(ColorScale scale);

// The key of the color bar's orientation, "vertical" or "horizontal", and
// whether a key is the vertical one's (mitcad#7830).
QString barOrientationKey(bool vertical);
bool isVerticalBar(const QString& key);

// Whether a quantity's low values are the ones to mind: a safety factor, a
// fatigue life, the lift left before the stall (mitcad#6725).
bool lowIsWorse(const QString& quantity);

// Whether a quantity's sign is only its direction, so that its peak is the
// value farthest from zero (mitcad#7529): a displacement along an axis, a
// stress component, a principal stress.
bool peakIsMagnitude(const QString& quantity);

// The triangles a results mesh's colors are drawn on (coloredSurface): three
// vertices each, the mesh's own and from its `vertices()` on the `zeros`, the
// places where the value passes zero between two of its vertices.
struct ColoredSurface {
  struct Zero {
    int from = 0;
    int to = 0;
    double share = 0.0; // of the way from `from` to `to`
  };
  std::vector<int> triangles;
  std::vector<Zero> zeros;
};

struct ResultsMesh {
  std::vector<float> points;  // x, y, z per vertex
  std::vector<float> values;  // one per vertex; not a number where it is not known
  // Whether some vertex has no value (a body without a yield strength has no
  // safety factor): drawn in the bodies' gray, not on the scale.
  bool withoutValue = false;
  std::vector<int> triangles; // three vertices each, from 0
  // The element each triangle is of, of a structural study (mitcad#8205): what
  // `simulation_element` is asked for under the pointer, with the results it is
  // of; empty where there is nothing to read, as on a shape in motion.
  std::vector<int> elements;
  QString results;
  // Whether each element has its own stress or strain, which may jump at a node
  // it shares, and not the average there.
  bool unaveraged = false;
  std::optional<double> time; // the moment of a drop study, s
  // Show Mesh (mitcad#3352): the element edges on the outside, two
  // vertices each; the markers of the lowest and highest values (the
  // `min_at` and `max_at` of simulation_field) or of the worst elements
  // (simulation_mesh's `worst`), drawn while `showMarkers` is set.
  std::vector<int> edges;
  // The surface's sharp edges (creaseEdges), two vertices each: drawn while
  // `edges` has none, since the colors are not shaded (mitcad#6074).
  std::vector<int> creases;
  // Drawn over the colors when asked for (mitcad#6728), two vertices each,
  // so that they move with the shape: the elements' edges and a grid of
  // evenly spaced lines (simulation_field's `mesh_edges` and `grid`); and
  // the study's supports and loads where the shape has them (`glyphs`).
  std::vector<int> elementEdges;
  std::vector<int> grid;
  GlyphSet glyphs;
  std::vector<ResultsMarker> markers;
  bool showMarkers = false;
  // The study's probes labeled (simulation_field's `probes`), and a
  // section's cut face: its last `cutTriangles` triangles (mitcad#3881).
  std::vector<ResultsProbe> probes;
  int cutTriangles = 0;
  double min = 0.0;
  double max = 0.0;
  QString study;
  QString loadCase;
  QString quantity; // von_mises, displacement, ...
  QString unit;     // mm or MPa
  double scale = 0.0;
  // The legend's title (the quantity's name, translated, and the load
  // case), set by the window; whether the results are of the design as
  // it is now.
  QString title;
  // The title's parts, for a bar that stands (LegendText::heading): the
  // quantity's name and "Load case: Service"; empty: the title is one.
  QString quantityTitle;
  QString caseTitle;
  bool current = true;
  // The viewer's options (mitcad#5178): iso-surfaces, the undeformed
  // outline (segments, six floats each), another study or load case shown
  // beside (its name and load case; one range over both), the legend's
  // range (automatic: the values' own; fixed: `rangeMin` to `rangeMax`)
  // and its bands (0: smooth colors; 2 or more: that many flat bands).
  std::vector<ResultsIso> isoSurfaces;
  std::vector<float> outline;
  QString besideStudy;
  QString besideCase;
  bool besideCurrent = true;
  // Its results, its first triangle and how far along X it stands off its own
  // place (mitcad#8205).
  QString besideResults;
  int besideFromTriangle = 0;
  double besideOffset = 0.0;
  bool fixedRange = false;
  double rangeMin = 0.0;
  double rangeMax = 0.0;
  int bands = 0;
  // The colors of the values (mitcad#6728).
  ColorScale colorScale = ColorScale::BlueToViolet;
  // The color bar stands with the highest value at its top, beside round
  // values (mitcad#7830); else it lies, the highest value on the right.
  bool verticalBar = false;
  // Said after the legend's last line (mitcad#6152: which color stands for
  // the places that never reach the temperature).
  QString note;
  // Of a nonlinear study that is still being solved (mitcad#6969): the share
  // of the full load the shown load step carries (0: the solve is done),
  // told under the legend.
  double soFar = 0.0;
  // A printed part's infill zones (mitcad#6068), of the quantities
  // infill_zones and infill_density: the legend lists them.
  std::vector<InfillZone> zones;
  // What a flow study draws beside its colored bodies, or alone (arrows,
  // lines, marked points; mitcad#6074), and that it has no deformation: the
  // legend's last line then says nothing of one.
  FlowScene scene;
  bool rigid = false;
  // An airflow's (mitcad#6076): its first `plainVertices` vertices, the
  // bodies' surface, drawn in the bodies' own color and not on the scale
  // (Flow speed colors the lines and a section, not the bodies); its
  // vortices and moving dots.
  int plainVertices = 0;
  // A shape and not a field over it (a topology study's): lit in the scale's
  // middle color.
  bool oneColor = false;
  std::shared_ptr<const AirflowPicture> airflow;
  // What a panel sets, drawn before any solve (MainWindow::showFlowSetting),
  // and no result: the legend does not ask to check it.
  bool setting = false;
  // A fatigue study's (mitcad#6150): the colors by the values' logarithms (a
  // life in cycles), and the value that stands for itself and everything
  // over it (0: none), written "1 000 000 000 cycles or more".
  bool logarithmic = false;
  double orMore = 0.0;

  int vertices() const { return static_cast<int>(points.size() / 3); }
  // Whether the colors go by the values' magnitudes (mitcad#7529): Green to
  // Red of a quantity whose peak may be negative, so that red is on the
  // largest movement or stress whichever way it points. The values
  // themselves (markers, probes, tables) keep their signs.
  bool byMagnitude() const;
  // The range the colors span: the fixed one, else the values'. By
  // magnitude, from zero to the largest of them, or the magnitudes the fixed
  // range covers.
  double colorMin() const;
  double colorMax() const;
  // Where `value` lies on the colors (0 to 1): on the range, banded.
  double colorAt(double value) const;
  // The colors of the scale from the lowest value to the highest, evenly
  // apart, for a light or a dark view background: everything drawn on the
  // scale takes them here, as the legend does. Traffic Palette runs the other
  // way for a quantity whose low values are the bad ones (reversed), so that
  // red is always the end to mind (mitcad#6725).
  // Values that are all zero have no peak: by magnitude the scale is then
  // its first color alone.
  std::vector<QColor> scaleColors(bool dark) const;
  bool reversed() const;
  // The triangles of the vertices from `first` on, to be drawn with a color at
  // each vertex. By magnitude those whose corners have opposite signs are cut
  // where the value is zero: the colors between two corners are mixed from
  // theirs, which alone would show no zero between -5 and 5.
  ColoredSurface coloredSurface(int first) const;
  // The color at each vertex of that surface, the mesh's own and then the
  // `zeros`: the bodies' gray where the value is not known.
  std::vector<QColor> surfaceColors(const ColoredSurface& surface, bool dark) const;
  // The color of a marker's dot: the scale's first at the lowest value's
  // place, its last at the highest's and the worst elements'; by magnitude
  // the color of the marker's value.
  QColor markerColor(const ResultsMarker& marker, bool dark) const;
  // A value of the mesh as the legend writes it (legendValue), with "or
  // more" at the largest value told.
  QString valueText(double value, int digits = 3) const;
  int triangleCount() const { return static_cast<int>(triangles.size() / 3); }
  bool empty() const { return triangles.empty() && scene.empty(); }
  // Whether the legend shows the color scale: colored bodies, or lines
  // colored by a value.
  bool hasScale() const { return !triangles.empty() || scene.coloredLines(); }
  // The answer of `simulation_field` or `simulation_mesh`; empty when the
  // study is neither solved nor meshed or its arrays do not agree.
  static ResultsMesh of(const QJsonObject& field);
  // "Simulation results overlay: Bracket Service von_mises, 480 vertices,
  // 640 triangles, 0.42 to 61.8 MPa", "Simulation results overlay: none".
  QString log() const;
  // A marker's label in the view: "Max 61.8 MPa", "Min 0.42 MPa" (the
  // mesh's highest and lowest values in its unit), "0.12" (a worst
  // element's radius ratio); a hidden value's as hiddenTexts.
  QString markerLabel(const ResultsMarker& marker) const;
  // The values beyond the shown ones that nothing drawn shows: "highest
  // inside: 70 MPa", with a section "highest not shown: 70 MPa".
  QStringList hiddenTexts() const;
  // "Simulation markers: Bracket min 0.42 MPa, max 61.8 MPa", "Simulation
  // markers: Bracket 3 worst elements, lowest quality 0.12", "Simulation
  // markers: none" (none shown): the log line the UI tests read.
  QString markersLog() const;
  // A probe's label in the view (mitcad#3881): "P1 12.3 MPa", "P1 outside
  // the bodies".
  QString probeLabel(const ResultsProbe& probe) const;
  // "Simulation probes: Bracket P1 12.3 MPa, P2 outside", "Simulation
  // probes: none"; "Simulation section: Bracket 120 cut triangles",
  // "Simulation section: none": the log lines the UI tests read.
  QString probesLog() const;
  QString sectionLog() const;
  // "Simulation view options: Bracket 2 iso-surfaces, outline 12
  // segments, beside Fine, fixed range 0 MPa to 50 MPa, 5 bands, mesh
  // edges 960, grid 212, 1 supports, 2 loads, colors green_to_red"
  // (red_to_green for a reversed scale),
  // "Simulation view options: none" (mitcad#5178): the UI tests' line.
  QString optionsLog() const;
};

// Where a value lies on the scale, 0 at `min` and 1 at `max`, clamped;
// the middle when the scale has no width.
double scaleOf(double value, double min, double max);

// `t` (0 to 1) put on the middle of its band when the scale has `bands`
// flat bands (mitcad#5178); `t` itself for fewer than two.
double bandedScale(double t, int bands);

// The scale's colour at `t` (0 to 1): from `low` through `mid` (at 0.5) to
// `high`, mixed in sRGB.
QColor scaleColor(double t, const QColor& low, const QColor& mid, const QColor& high);
// The same through any number of colors, evenly spaced from 0 to 1
// (mitcad#6728).
QColor scaleColor(double t, const std::vector<QColor>& stops);

// A round size (1, 2 or 5 times a power of ten) for a grid of about ten lines
// along the longest side of the mesh's box, in a unit of `unit` mm
// (mitcad#6728); 0 for a mesh without points.
double gridSizeFor(const ResultsMesh& mesh, double unit);

// A unit normal per vertex: the area-weighted mean of its triangles'.
std::vector<float> vertexNormals(const ResultsMesh& mesh);

// The edges, two vertices each, where the surface turns by more than
// `degrees` or ends. Vertices at the same place count as one: a surface made
// face by face has its own along the faces' borders.
std::vector<int> creaseEdges(const ResultsMesh& mesh, double degrees = 30.0);

// A value as the legend writes it: three significant digits, the unit
// after a no-break space (withUnit; "61.8 MPa", "0.00512 mm"); a number of
// cycles in full, kept with its word the same way ("84 100 cycles"). A log
// line made from it goes through loggedText.
QString legendValue(double value, const QString& unit, int digits = 3);

// A number of cycles in full to three digits, its thousands apart by
// no-break spaces: "84 100", "1 000 000 000", "0.25" under one.
QString cyclesText(double cycles);

// The legend card's texts: its title, the lowest and highest values at
// the color bar's ends (with more digits where three would write a range as
// one value), and its last line (the deformation's scale, and "out of date"
// when the design changed since the solve).
struct LegendText {
  QString title;
  // The title in parts for a bar that stands, one under the other: the
  // result, then its load case, what is beside it and the study
  // (mitcad#8158). One part where the title has no more.
  QStringList heading;
  QString low;
  QString high;
  QString footer;
  // The palette's name where it is not the default one, "(reversed)" after
  // it when red is at the lowest value: in the words of a report's caption
  // and in the log. The card has the colors themselves (mitcad#7830).
  QString palette;
  // A line for each infill zone (mitcad#6068), "15 %: 52 % of the infill",
  // drawn under the last line, each with its color.
  QStringList zones;
  // A flow study's lines under it: what its arrows and lines are.
  QStringList scene;
  // The last line, grey: that simulation is experimental; empty for a
  // picture that is no result. Neither in the log nor in the words.
  QString notice;
};
LegendText legendText(const ResultsMesh& mesh);
// "Simulation legend: Von Mises stress, Service: 0.42 MPa to 61.8 MPa;
// Deformation ×12.5": the log line the UI tests read; an infill's zones
// after it, "; zones 15 %: 52 % of the infill, ...". Ordinary spaces.
QString legendLog(const LegendText& text);
// The legend under a report picture's caption (mitcad#5179): "0 MPa to
// 61.8 MPa; Deformation ×12.5; 8 bands; palette: Traffic Palette".
QString legendWords(const LegendText& text);

} // namespace mitcad::simulate
