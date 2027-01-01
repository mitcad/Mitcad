// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Light sources (mitcad#4698, GitHub
// mitcad/Mitcad#1630; app/COMMANDS.md "Light sources of the modeling
// view"): how the modeling view lights the shaded bodies. Three directional
// lights that turn with the camera (Main light, Backlight, Fill light), each
// with its own on/off, Horizontal angle, Vertical angle, color and intensity,
// and the Ambient light with its color and intensity.
//
// The angles say where a light comes from, seen from the camera: Horizontal
// angle 0 is behind the viewer's head, positive to the right, 180 (or -180)
// behind the model; Vertical angle 0 is level with the eye, positive from
// above. The defaults balance the lights so that the light on a face never
// passes 95 % of what a white face can show and never falls under the
// ambient 30 %, and so that the faces of a box seen from an isometric view
// differ by at least 14 % (the unit test view_lighting). Before, one key
// light of full strength gave a face turned to it 109 % and its material's
// highlight (kBrassSpecular) up to 99 % more on the faces near its half-way
// vector, which washed out to white as a whole; the Main light's highlight
// is 65 % of that, and the bodies' weaker neutral highlight (kBodySpecular,
// mitcad#4846) a quarter of white: no face washes out.
//
// A setting of the user's, kept in the application's settings under
// "view/lights/" (lightingSettingsKeys) and shared by every design and
// window; older settings without them read as the defaults. The bodies' and
// faces' appearances stay the design's; edges, the selection and the hover
// are unlit and keep their colors; the rendered view's lights are Render
// Environment's. Brightness in Dark (view/ShadedBrightnessPreference.hpp)
// scales all of them alike in the dark theme. The view applies them through
// OcctViewer::setLighting; a saved change relights every open window
// (ViewLightingNotifier::changed).

#include <array>

#include <QColor>
#include <QObject>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {

constexpr int kMinLightHorizontal = -180;
constexpr int kMaxLightHorizontal = 180;
constexpr int kMinLightVertical = -90;
constexpr int kMaxLightVertical = 90;
constexpr int kMinLightIntensity = 0;
constexpr int kMaxLightIntensity = 100;

// What the view's materials make of the lights. A body is drawn with OCCT's
// default shading material given the body's color (AIS_Shape::SetColor on
// Graphic3d_NameOfMaterial_Brass): it reflects a quarter of the ambient
// light (AmbientCoef), all of the directional lights' (DiffuseCoef 1), and
// adds a highlight, Blinn at a shininess of 0.65 x 128; OCCT's other
// materials (Plastified) reflect the same quarter of the ambient light.
// OcctViewer gives the ambient light 1 / kAmbientReflectance times its
// intensity, so that a body shows the Ambient light's intensity of its
// color where no other light falls, as lightReaching counts it.
constexpr double kAmbientReflectance = 0.25;
// The bodies' highlight in the modeling view (mitcad#4846): neutral, a
// quarter of white, at the material's own shininess (OcctViewer's
// setBodyHighlight sets it on the bodies' material). The material's own
// highlight (kBrassSpecular, a warm 99 % of white) still washed a flat face
// within a few degrees of the Main light's half-way vector out to white
// with the balanced lights: 0.91 of light there and 0.65 of highlight on
// top. With this one that face takes at most 0.89 of white in the body
// color (the light theme), no face the camera sees passes it, and a face
// turned 5° from it stays apart from it. The appearances saved in the
// design, Render Environment and the path tracer do not use it.
constexpr std::array<double, 3> kBodySpecular = {0.25, 0.25, 0.25};
constexpr double kBodyShininess = 0.65 * 128.0;
// OCCT's default material's highlight, the bodies' before mitcad#4846 (the
// unit test view_lighting keeps it as the reported case).
constexpr std::array<double, 3> kBrassSpecular = {0.992, 0.941, 0.808};

// The directional lights, in the order the section lists them.
enum class ViewLightRole { Main = 0, Back = 1, Fill = 2 };
constexpr int kViewLightCount = 3;

struct DirectionalViewLight {
  bool on = true;
  int horizontal = 0; // degrees, kMinLightHorizontal to kMaxLightHorizontal
  int vertical = 0;   // degrees, kMinLightVertical to kMaxLightVertical
  QColor color = QColor(Qt::white);
  int intensity = 50; // percent, kMinLightIntensity to kMaxLightIntensity

  bool operator==(const DirectionalViewLight& other) const {
    return on == other.on && horizontal == other.horizontal && vertical == other.vertical &&
           color.rgb() == other.color.rgb() && intensity == other.intensity;
  }
  bool operator!=(const DirectionalViewLight& other) const { return !(*this == other); }
};

struct ViewLighting {
  std::array<DirectionalViewLight, kViewLightCount> lights;
  QColor ambientColor = QColor(Qt::white);
  int ambientIntensity = 30; // percent
  // What the shaded view adds to the lights (mitcad#8209,
  // view/ShadingEffects.hpp); lightReaching does not count them.
  bool groundShadows = false;
  bool ambientOcclusion = false;

  // The balanced setup: Main light from the upper left (-45°, 30°, 65 %),
  // Backlight from behind above (165°, 40°, 30 %), Fill light from the
  // right a little below (60°, -10°, 25 %), all white, Ambient light white
  // at 30 %.
  static ViewLighting defaults();

  DirectionalViewLight& light(ViewLightRole role) { return lights[static_cast<int>(role)]; }
  const DirectionalViewLight& light(ViewLightRole role) const { return lights[static_cast<int>(role)]; }

  bool operator==(const ViewLighting& other) const {
    return lights == other.lights && ambientColor.rgb() == other.ambientColor.rgb() &&
           ambientIntensity == other.ambientIntensity && groundShadows == other.groundShadows &&
           ambientOcclusion == other.ambientOcclusion;
  }
  bool operator!=(const ViewLighting& other) const { return !(*this == other); }
  bool isDefault() const { return *this == defaults(); }

  // Every value bounded to its range, every color opaque.
  ViewLighting bounded() const;

  // The settings under "view/lights/"; a key that is missing or holds no
  // value of its kind is the default's, a number outside its range bounded.
  static ViewLighting load(const QSettings& settings);
  void save(QSettings& settings) const;
  // "main on -45° 30° #ffffff 65%, back on 165° 40° #ffffff 30%, fill on
  // 60° -10° #ffffff 25%, ambient #ffffff 30%", then ", ground shadows on"
  // and ", ambient occlusion on" while they are, for the log.
  QString describe() const;
};

// The settings' id of a light ("main", "back", "fill").
QString viewLightId(ViewLightRole role);
// Every key ViewLighting keeps (Export and Import Settings, mitcad#4698).
QStringList lightingSettingsKeys();

// A light in linear RGB, as the view's lights take it.
struct LinearRgb {
  double red = 0.0;
  double green = 0.0;
  double blue = 0.0;
};

// An sRGB channel (0 to 1) in linear light and back.
double linearFromSrgb(double channel);
double srgbFromLinear(double channel);

// A light's color at `percent` intensity, scaled by `scale` (Brightness in
// Dark's share, 1 in the light theme), in linear RGB.
LinearRgb lightColor(const QColor& color, int percent, double scale);

// The unit vector towards a light at `horizontal` and `vertical` degrees, in
// the camera's frame: x to the right, y up, z towards the viewer.
std::array<double, 3> lightSource(int horizontal, int vertical);

// The light that reaches a face of unit `normal` (in the camera's frame) in
// linear RGB: the ambient light and each light that is on by how squarely it
// falls on the face (Lambert), at `scale`. The share of its color a body's
// face shows before its material's highlight (kBodySpecular times
// highlightReaching at kBodyShininess); the view clips each channel at 1.
LinearRgb lightReaching(const ViewLighting& lighting, const std::array<double, 3>& normal, double scale = 1.0);

// The highlights of the lights that are on on a face of unit `normal` seen
// from the camera (Blinn: the half-way vector between the light and the
// viewer to the power `shininess`), at `scale`. A body adds it times
// kBodySpecular at kBodyShininess, as the Preview does.
LinearRgb highlightReaching(const ViewLighting& lighting, const std::array<double, 3>& normal, double shininess,
                            double scale = 1.0);

// The most light a face the camera sees can take (mitcad#5422): the highest
// channel of lightReaching over the normals turned towards the viewer (z at
// least 0; a face seen from behind is lit as one turned to the viewer),
// sampled every degree, at `scale`. 0 when no light is on. The selection's
// lit fill reflects its color divided by it (OcctViewer's
// selectionFillReflectance): the face turned most to the lights shows the
// chosen color itself, every other face less, none more, so that no face
// washes out to white whatever Light sources and Brightness in Dark hold.
double brightestLight(const ViewLighting& lighting, double scale = 1.0);

// The application's lighting (QSettings of the application), read each time.
ViewLighting savedViewLighting();
// Saves it (bounded) and tells ViewLightingNotifier; false when it was
// already so.
bool saveViewLighting(const ViewLighting& lighting);

// Tells the windows that the lighting changed (saveViewLighting), so that
// they light their views with it.
class ViewLightingNotifier : public QObject {
  Q_OBJECT

public:
  static ViewLightingNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
