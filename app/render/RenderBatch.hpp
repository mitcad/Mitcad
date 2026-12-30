// SPDX-License-Identifier: MIT
#pragma once

// The final render to an image file (mitcad#48, docs/rendering.md "Final
// render"), as Render Image and `mitcad-cli render` ask for it: the
// scene, the camera framed for the image, the job file and the render
// worker in its batch mode (mitcad-render --batch). Qt Core and Gui and
// OCCT, no widgets, so that the command line tool shares it.

#include <array>
#include <optional>
#include <string>
#include <vector>

#include <QColor>
#include <QJsonObject>
#include <QObject>
#include <QRectF>
#include <QSize>
#include <QString>
#include <QStringList>

#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "framework/Appearances.hpp"
#include "platform/MacChrome.hpp"
#include "render/RenderScene.hpp"
#include "render/Renderer.hpp"

class QProcess;
class QTimer;

namespace mitcad {
struct RenderedGroup; // view/FarGroups.hpp
}

namespace mitcad::render {

// Faces of a body with an appearance of their own (mitcad#53): their
// indices in the shape (geometry::Shape's order, as meshOf meshes them).
struct SceneFaces {
  std::vector<int> faces;
  Appearance appearance;
};

// A body as the final render sees it: its shape, where it is placed, its
// appearance (an empty id: the renderer's default grey) and its faces'.
struct SceneBody {
  std::string name;
  TopoDS_Shape shape;
  gp_Trsf placement;
  Appearance appearance;
  std::vector<SceneFaces> faces = {};
  // The way its own wood grain runs (BodyDisplay::grain, mitcad#2604).
  std::optional<std::array<double, 3>> grain = std::nullopt;
  // Transparent (mitcad#1093): drawn with seeThrough's opacity.
  bool transparent = false;
};

// A body's appearance as the renderer's material (mitcad#46); the default
// look keeps the renderer's default material. A texture whose image file
// was found (AppearanceTexture::file, resolveTextureMaps) gives the base
// colour (mitcad#53), and so each map of its set whose file was found
// (mitcad#314).
MaterialData materialOf(const Appearance& appearance);

// The materials of faces with appearances of their own.
std::vector<FaceMaterial> faceMaterialsOf(const std::vector<SceneFaces>& faces);

// A transparent body (mitcad#1093) as the rendered view shows it: the
// opacity of its material and of its faces' materials times
// kTransparentOpacity, its appearances otherwise as they are.
constexpr float kTransparentOpacity = 0.3f;
void seeThrough(BodyData& body);

// Which images of the appearances' textures are not drawn, and why ("Wood:
// the image ... is missing, its base colour is shown", "Wood: the normal
// map is left out, the image ... is missing"), each once; empty when all
// are.
QStringList missingTextures(const std::vector<const Appearance*>& appearances);

// The bodies' triangles (their display triangulations; faces without one
// are meshed) by content hash, and the bodies with their placements and
// materials (writeSceneFile writes it). Reads the shapes' triangulations:
// in the application only while no job computes them.
SceneUpdate sceneOf(const std::vector<SceneBody>& bodies);

// The worker's "environment" command (RenderProtocol.hpp) for the
// document's render settings: the environment with an image path made
// absolute against the design's folder, the ground, and whether the camera
// sees the environment (not when `transparent`: an image with an alpha
// channel shows only the bodies and their shadows).
QJsonObject environmentCommand(const QJsonObject& settings, const QString& documentFolder,
                               bool transparent = false);

// A camera: eye, target and up (mm), its projection and half the height
// it shows at the target, seen in a view of `aspect` (width / height).
struct Camera {
  std::array<double, 3> eye{0, -1, 0};
  std::array<double, 3> target{0, 0, 0};
  std::array<double, 3> up{0, 0, 1};
  bool perspective = false;
  double halfHeight = 100.0;
  double aspect = 1.0;
  // The box of the bodies it frames, when it leaves out others absurdly far
  // away (ViewData::bounds, mitcad#7847).
  std::optional<ViewBounds> bounds = std::nullopt;
};

// The camera of a named view (the `named_views` query's entry) for an
// image of `aspect`: the view's height spans the image's height, as the 3D
// view shows a named view (mitcad#959).
Camera namedViewCamera(const QJsonObject& view, double aspect);

// An orthographic camera along `direction` (from the eye to the design)
// with `up` that fits `box` (its bounding sphere, with a little margin; a
// portrait image fits the width) into an image of `aspect`; about the
// origin when the box is void. `mitcad-cli render --view` and the Render
// workspace's standard views in Render All Shots (mitcad#5432) share it.
Camera fittedCamera(const gp_Dir& direction, const gp_Dir& up, const Bnd_Box& box, double aspect);

// Has an image of `size` rendered about the group of bodies the camera looks
// at, where the scene's bodies are in several groups absurdly far apart
// (`groups`, their boxes; mitcad#7852): Camera::bounds, and an orthographic
// camera beside the group (mitcad::renderedGroup). A camera that has its
// bounds, and any camera of a scene in one group, stays as it is.
void frameGroup(Camera& camera, const QSize& size, const std::vector<Bnd_Box>& groups);
// The same for a group found already.
void frameGroup(Camera& camera, const RenderedGroup& group);

// The box of a scene's bodies as placed; void without any.
Bnd_Box sceneBox(const SceneUpdate& scene);
// The place a render through `camera` is made about (mitcad#7853): by the
// bodies the camera frames (Camera::bounds, after frameGroup), else by
// `bodies`, the box of the whole scene. Zero near the design's origin.
Origin originOf(const Camera& camera, const Bnd_Box& bodies);
// A "view" (finalView; the "view" command) and an "environment" command of
// the design as the worker gets them, about `origin`: eye, target and bounds;
// the ground's height and the lights that do not follow the camera.
QJsonObject viewAbout(QJsonObject view, const Origin& origin);
QJsonObject environmentAbout(QJsonObject command, const Origin& origin);

// The standard views as the View menu has them, by their lower-case names
// (front, back, left, right, top, bottom, iso): the direction from the eye
// to the design and up. False for another name.
bool standardViewAxes(const QString& name, gp_Dir& direction, gp_Dir& up);

// The image's size in pixels for the render settings' `output` section:
// width x height, or with aspect `view` as high as `viewAspect` makes it.
QSize outputSize(const QJsonObject& output, double viewAspect);

// The part of a view of `view` size the image of `image` size shows: the
// largest rectangle of the image's aspect in the middle of the view (the
// frame the view shows for a fixed aspect).
QRectF imageFrame(const QSizeF& view, const QSizeF& image);

// The worker's "view" for an image of `size` through the camera: what the
// image's frame (imageFrame) shows of the camera's view.
QJsonObject finalView(const Camera& camera, const QSize& size);

// The file name extension of an `output.format` (png, png16, jpeg, exr).
QString outputExtension(const QString& format);

// The batch job (mitcad-render --batch, docs/rendering.md "Final render")
// for the document's render settings: the scene file, the environment,
// the view (finalView), the output section with the image's `path`, the
// film, the background behind the bodies (sRGB, a gradient from `top` to
// `bottom`: the view's or the settings' colour) and, when `previewPath` is
// not empty, a small preview image there. `view` and the settings are the
// design's; the job has them about `origin`, as the scene file has the bodies
// (writeSceneFile with the same one).
QJsonObject finalJob(const QJsonObject& settings, const QString& documentFolder, const QString& scenePath,
                     const QJsonObject& view, const QString& imagePath, const QColor& top, const QColor& bottom,
                     const QString& previewPath, const Origin& origin = Origin{});

// The worker's executable: MITCAD_RENDER_WORKER, else mitcad-render next to
// the running executable (shippedWorkerExecutable); empty when there is
// none. mitcad-cli's; the application also takes the worker picked in
// Preferences (RenderClient::workerChoice, mitcad#1332).
QString workerExecutable();
QString shippedWorkerExecutable();

// A final render in the render worker (mitcad-render --batch --control):
// writes nothing itself; starts the process with a job file, checks its
// protocol version and reports its progress, previews and result. The
// worker stops when it is cancelled or this object is gone.
class FinalRender : public QObject {
  Q_OBJECT

public:
  explicit FinalRender(QObject* parent = nullptr);
  ~FinalRender() override;

  // Writes `job` to `jobPath` and starts `worker` on it; false (and
  // failed() later) when the job cannot be written or there is no worker.
  // A caller that writes the next job or scene into the same files waits
  // for exited() of the last render first (mitcad#4556): its worker may
  // still be ending after finished().
  bool start(const QString& worker, const QJsonObject& job, const QString& jobPath);
  // Asks the worker to stop, and ends it if it does not at once;
  // cancelled() follows once it is gone, or exited() when it had finished
  // its image already.
  void cancel();
  // Rendering: started and not done yet.
  bool isRunning() const;
  // A worker process is there: rendering, or done and still ending.
  bool hasProcess() const;
  qint64 processId() const;
  // The device the worker renders on (its "ready", then any "device": the
  // CPU took over; mitcad#50).
  QString deviceLabel() const { return m_deviceLabel; }
  // The worker said hello in this protocol version: it started (a picked
  // worker that did not gives way to the shipped one, mitcad#1332).
  bool greeted() const { return m_greeted; }

signals:
  void ready(const QString& renderer);
  // Samples so far of `total`, seconds since the render started, and an
  // estimate of the seconds left (negative: not known yet).
  void progress(int samples, int total, double seconds, double remaining);
  // The image so far as a small PNG at `path`.
  void preview(const QString& path, int samples);
  void warning(const QString& message);
  // The image file is written.
  void finished(const QString& path, const QSize& size, int samples, double seconds);
  // After finished(): the worker has exited, so the job and scene files it
  // read are free again (mitcad#4556). `problem` is empty when it ended
  // with exit status 0 or as cancel() asked, else says what went wrong.
  void exited(const QString& problem);
  void failed(const QString& reason);
  void cancelled();

private:
  void readOutput();
  void handle(const QJsonObject& event);
  void ended(int exitCode, bool crashed);

  QProcess* m_process = nullptr;
  mac::ProcessActivity m_activity;
  QTimer* m_killTimer;
  QByteArray m_pending;
  QString m_lastError;
  QString m_deviceLabel;
  bool m_greeted = false;
  bool m_done = false;
  bool m_cancelling = false;
};

} // namespace mitcad::render
