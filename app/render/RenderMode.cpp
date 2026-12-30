// SPDX-License-Identifier: MIT
#include "render/RenderMode.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <optional>
#include <string>
#include <utility>

#include <QDir>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QMargins>
#include <QRectF>
#include <QSizeF>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include <Graphic3d_Camera.hxx>
#include <gp_Trsf.hxx>

#include "../mcp/LogNames.hpp"
#include "OcctViewer.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/ManipulatorOverlay.hpp"
#include "framework/ViewHintPlace.hpp"
#include "render/FramePace.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderClient.hpp"
#include "render/RenderDecals.hpp"
#include "render/RenderDevice.hpp"
#include "render/RenderImage.hpp"
#include "render/RenderMesh.hpp"
#include "render/RenderScene.hpp"
#include "view/FarGroups.hpp"

namespace mitcad {

namespace {

// How long a message stays over the view.
constexpr int kMessageMilliseconds = 10000;
// The widest a message over the view gets (less where the room between the
// cards floating over the view is narrower).
constexpr double kMessageWidth = 520.0;
// Meshes no scene shows any more that are kept for a while (a body shown
// again, an undone change): the hashes of shapes' meshes, and the meshes
// the worker holds (at most so many, of at most so many bytes).
constexpr std::size_t kKeptShapes = 64;
constexpr std::size_t kKeptWorkerMeshes = 64;
constexpr std::size_t kKeptWorkerBytes = std::size_t(256) << 20;

std::size_t bytesOf(const render::MeshData& mesh) {
  return (mesh.positions.size() + mesh.normals.size() + mesh.uvs.size()) * sizeof(float) +
         mesh.indices.size() * sizeof(std::uint32_t);
}

QString joined(const QJsonValue& list) {
  QStringList items;
  for (const QJsonValue& item : list.toArray()) {
    items << item.toString();
  }
  return items.isEmpty() ? QStringLiteral("-") : items.join(QStringLiteral(", "));
}

QJsonArray vector3(const gp_XYZ& v) { return QJsonArray{v.X(), v.Y(), v.Z()}; }

render::ViewTransform viewTransformOf(const QString& name) {
  if (name == QLatin1String("filmic")) {
    return render::ViewTransform::Filmic;
  }
  if (name == QLatin1String("neutral")) {
    return render::ViewTransform::Neutral;
  }
  return render::ViewTransform::Standard;
}

QColor srgbOf(const QJsonValue& value) {
  const QJsonArray rgb = value.toArray();
  if (rgb.size() != 3) {
    return Qt::white;
  }
  return QColor::fromRgbF(static_cast<float>(rgb.at(0).toDouble()), static_cast<float>(rgb.at(1).toDouble()),
                          static_cast<float>(rgb.at(2).toDouble()));
}

// The user's lights for the log (mitcad#54): ", 2 lights (1 off)".
QString lightsText(const QJsonArray& lights) {
  int off = 0;
  for (const QJsonValue& light : lights) {
    off += light.toObject().value(QStringLiteral("enabled")).toBool(true) ? 0 : 1;
  }
  return off == 0 ? QStringLiteral(", %1 lights").arg(lights.size())
                  : QStringLiteral(", %1 lights (%2 off)").arg(lights.size()).arg(off);
}

int renderSamples() {
  const int samples = qEnvironmentVariableIntValue("MITCAD_RENDER_SAMPLES");
  return samples > 0 ? samples : 64;
}

// MITCAD_RENDER_SCALE (mitcad#7669), for a UI test that reads the colours of
// the rendered view and not its sharpness: the part of the view's width and
// height that the worker renders, 0.1 to 1; the frame is stretched over the
// view. 1 without it or for another value.
double renderScale() {
  bool number = false;
  const double scale = qEnvironmentVariable("MITCAD_RENDER_SCALE").toDouble(&number);
  // Written so that a NaN is refused too.
  return number && scale >= 0.1 && scale <= 1.0 ? scale : 1.0;
}

} // namespace

RenderMode::RenderMode(OcctViewer& viewer, std::function<void(QObject*, std::function<void()>)> whenIdle,
                       QObject* parent)
    : QObject(parent), m_viewer(viewer), m_whenIdle(std::move(whenIdle)), m_client(new render::RenderClient(this)),
      m_messageTimer(new QTimer(this)), m_frameTimer(new QTimer(this)) {
  connect(m_client, &render::RenderClient::ready, this, &RenderMode::workerReady);
  connect(m_client, &render::RenderClient::failed, this, &RenderMode::workerFailed);
  connect(m_client, &render::RenderClient::workerFallback, this, &RenderMode::workerFallback);
  connect(m_client, &render::RenderClient::deviceInUseChanged, this, &RenderMode::deviceInUseChanged);
  connect(m_client, &render::RenderClient::sceneApplied, this, &RenderMode::sceneApplied);
  connect(m_client, &render::RenderClient::frameAvailable, this, &RenderMode::frameArrived, Qt::QueuedConnection);
  m_frameTimer->setSingleShot(true);
  connect(m_frameTimer, &QTimer::timeout, this, &RenderMode::showFrame);
  // The CPU took over from the render device (mitcad#50): it renders, not as
  // asked, a warning (mitcad#1051).
  connect(m_client, &render::RenderClient::deviceFallback, this, [this](const QString& text) {
    if (m_enabled) {
      // A replacement process must become ready before we send it commands.
      m_ready = m_ready && m_client->isRunning();
      showMessage(text + QLatin1Char('.'), NoticeLevel::Warning);
    }
  });
  // The worker's complaints (an environment image it cannot read, the
  // studio lights instead): warnings.
  connect(m_client, &render::RenderClient::message, this, [this](const QString& text) {
    if (m_enabled) {
      showMessage(tr("Rendering: %1.").arg(text), NoticeLevel::Warning);
    }
  });
  connect(m_client, &render::RenderClient::finished, this, [this](std::uint64_t view, int samples, double seconds) {
    if (view == m_view) {
      qInfo().noquote() << QStringLiteral("Render view %1: %2 samples in %3 s").arg(view).arg(samples).arg(seconds, 0, 'f', 2);
      // Its last frame is out ("done" follows it) and waits no longer.
      m_viewDone = true;
      if (m_frameTimer->isActive()) {
        m_frameTimer->start(0);
      }
    }
  });
  m_documentVisible = viewer.documentVisible();
  connect(&viewer, &OcctViewer::documentVisibilityChanged, this, &RenderMode::setDocumentVisible);
  m_messageTimer->setSingleShot(true);
  m_messageTimer->setInterval(kMessageMilliseconds);
  connect(m_messageTimer, &QTimer::timeout, this, [this] {
    if (m_message) {
      m_message->hide();
    }
  });
  connect(&m_viewer, &OcctViewer::viewChanged, this, &RenderMode::viewChanged);
  // The view the user navigated to (mitcad#214).
  connect(&m_viewer, &OcctViewer::navigationFinished, this, &RenderMode::sendView);
  connect(&m_viewer, &OcctViewer::bodiesChanged, this, &RenderMode::scheduleScene);
  // The message keeps clear of the cards floating over the view's top,
  // which move with the window's width, and follows the view's size
  // (mitcad#3054).
  connect(&m_viewer, &OcctViewer::overlayInsetsChanged, this, &RenderMode::placeMessage);
  m_viewerFilter.install(&m_viewer);
}

RenderMode::~RenderMode() { m_client->stop(); }

void RenderMode::setEnabled(bool enabled) {
  if (enabled == m_enabled) {
    return;
  }
  m_enabled = enabled;
  m_frameTimer->stop();
  m_ready = false;
  m_held = false;
  m_viewResend = false;
  m_lastView.clear();
  // A new worker holds no meshes and no bodies.
  m_workerMeshes.clear();
  m_sceneBodies.clear();
  m_sceneBox = Bnd_Box();
  m_sceneSent = false;
  m_origin = render::Origin{};
  m_shapeMeshes.clear();
  for (const auto& [sequence, file] : m_meshFiles) {
    QFile::remove(file);
  }
  m_meshFiles.clear();
  m_sentEnvironment.clear();
  m_missingTextures.clear();
  m_sentLooks.clear();
  m_frame = render::Frame();
  if (m_message) {
    m_message->hide();
  }
  if (enabled) {
    qInfo().noquote() << QStringLiteral("Rendered view on");
    m_client->setDevice(render::renderDeviceChoice());
    m_viewer.setRenderedMode(true);
    if (isResting()) {
      // An output render runs (mitcad#5741): the worker starts after it.
      m_held = true;
      qInfo().noquote() << QStringLiteral("Rendered view rests during an output render: its worker starts after it");
    } else {
      m_client->start();
    }
  } else {
    qInfo().noquote() << QStringLiteral("Rendered view off");
    m_client->stop();
    m_viewer.setRenderedMode(false);
  }
}

int RenderMode::liveSamples() { return renderSamples(); }

void RenderMode::setPaused(bool paused) {
  if (paused == m_paused) {
    return;
  }
  m_paused = paused;
  qInfo().noquote() << (paused ? QStringLiteral("Rendered view paused") : QStringLiteral("Rendered view resumed"));
  if (m_enabled && m_ready && m_documentVisible) {
    m_client->send({{QStringLiteral("cmd"), QStringLiteral("pause")}, {QStringLiteral("paused"), paused}});
  }
  // A worker that an output render stopped while Pause was on starts now.
  if (!paused) {
    wake();
  }
}

void RenderMode::rest(const QObject* holder, bool resting) {
  if (holder == nullptr) {
    return;
  }
  const auto found = m_restHolders.find(holder);
  if (resting == (found != m_restHolders.end())) {
    return;
  }
  if (!resting) {
    disconnect(found->second);
    m_restHolders.erase(found);
    if (m_restHolders.empty()) {
      if (!m_held) {
        qInfo().noquote() << QStringLiteral("Rendered view rests no longer");
      }
      wake();
    }
    return;
  }
  const bool first = m_restHolders.empty();
  // A holder that goes away (a closed window, an export's job) lets go.
  m_restHolders.emplace(holder, connect(holder, &QObject::destroyed, this, [this, holder] { rest(holder, false); }));
  if (!first) {
    return;
  }
  if (!m_enabled) {
    qInfo().noquote() << QStringLiteral("Rendered view rests during an output render: the rendered view is off");
    return;
  }
  // The worker ends, and with it its render buffers, its device memory and
  // its threads (a paused session would keep them all, and a camera or
  // scene change would start it again); the last frame stays in the view.
  const qint64 pid = m_client->processId();
  const bool running = m_client->isRunning();
  m_client->stop();
  m_frameTimer->stop();
  m_ready = false;
  m_held = true;
  // Mesh files the stopped worker never read.
  for (const auto& [sequence, file] : m_meshFiles) {
    QFile::remove(file);
  }
  m_meshFiles.clear();
  qInfo().noquote() << (running ? QStringLiteral("Rendered view rests during an output render: worker stopped (pid %1)")
                                      .arg(pid)
                                : QStringLiteral("Rendered view rests during an output render: no worker running"));
}

void RenderMode::wake() {
  if (isResting() || !m_held || !m_enabled) {
    return;
  }
  if (m_paused) {
    qInfo().noquote() << QStringLiteral("Rendered view rests no longer: its worker starts at Resume");
    return;
  }
  m_held = false;
  qInfo().noquote() << QStringLiteral("Rendered view rests no longer: worker started");
  m_client->start();
}

void RenderMode::setDocumentVisible(bool visible) {
  if (visible == m_documentVisible) return;
  m_documentVisible = visible;
  if (!m_enabled || !m_ready) return;
  m_client->send({{QStringLiteral("cmd"), QStringLiteral("pause")}, {QStringLiteral("paused"), !visible || m_paused}});
  if (visible) {
    sendEnvironment();
    scheduleScene();
    sendView();
    showFrame();
    displayFrame();
  }
}

void RenderMode::deviceChanged() {
  if (!m_enabled) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Render device changed to %1: the worker starts again")
                           .arg(render::renderDeviceChoice());
  setEnabled(false);
  setEnabled(true);
}

void RenderMode::workerChanged() {
  if (!m_enabled) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Render worker changed to %1: the worker starts again")
                           .arg(render::RenderClient::workerPath());
  setEnabled(false);
  setEnabled(true);
}

void RenderMode::workerReady(const QString& renderer) {
  if (!m_enabled) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Render worker ready: %1").arg(renderer);
  m_ready = true;
  m_client->send(
      {{QStringLiteral("cmd"), QStringLiteral("pause")}, {QStringLiteral("paused"), !m_documentVisible || m_paused}});
  // The new worker needs its own camera, frame memory, environment and
  // meshes. The camera goes to it even when it is the last one sent (a
  // worker started again after an output render's rest, mitcad#5741).
  m_viewResend = true;
  m_sentEnvironment.clear();
  m_workerMeshes.clear();
  m_sceneSent = false;
  // Full-resolution previews (docs/rendering.md, "Previews"): none unless
  // asked for, as each costs a denoise of the whole view.
  QJsonArray previews;
  for (const QString& at : qEnvironmentVariable("MITCAD_RENDER_PREVIEWS").split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    previews.append(at.trimmed().toInt());
  }
  m_client->send({{QStringLiteral("cmd"), QStringLiteral("samples")},
                  {QStringLiteral("count"), renderSamples()},
                  {QStringLiteral("previews"), previews}});
  sendEnvironment();
  scheduleScene();
  // During a navigation, its end sends the view.
  if (!m_viewer.isNavigating()) {
    sendView();
  }
}

void RenderMode::setSettings(const QJsonObject& settings, const QString& documentFolder) {
  if (settings == m_settings && documentFolder == m_documentFolder) {
    return;
  }
  m_settings = settings;
  m_documentFolder = documentFolder;
  const QJsonObject film = settings.value(QStringLiteral("film")).toObject();
  m_look.exposure = static_cast<float>(film.value(QStringLiteral("exposure")).toDouble());
  m_look.transform = viewTransformOf(film.value(QStringLiteral("view_transform")).toString());
  if (!m_enabled || !m_ready || !m_documentVisible) {
    return;
  }
  const QString sent = m_sentEnvironment;
  sendEnvironment();
  if (m_sentEnvironment != sent) {
    // A render of its own: frames and "done" of a new view.
    m_lastView.clear();
    sendView();
  } else {
    displayFrame();
  }
}

QJsonObject RenderMode::environmentCommand() const {
  return render::environmentCommand(m_settings, m_documentFolder);
}

void RenderMode::sendEnvironment(bool moved) {
  if (!m_enabled || !m_ready || !m_documentVisible) {
    return;
  }
  const QJsonObject command = render::environmentAbout(environmentCommand(), m_origin);
  const QString key = QString::fromUtf8(QJsonDocument(command).toJson(QJsonDocument::Compact));
  if (key == m_sentEnvironment) {
    return;
  }
  // A change clears the previous environment's warning. Sending the initial
  // environment to a replacement worker keeps the device warning visible.
  if (!moved && !m_sentEnvironment.isEmpty() && m_message) {
    m_message->hide();
  }
  m_sentEnvironment = key;
  m_client->send(command);
  if (moved) {
    return;
  }
  const QJsonObject environment = command.value(QStringLiteral("environment")).toObject();
  const QJsonObject ground = command.value(QStringLiteral("ground")).toObject();
  qInfo().noquote() << QStringLiteral("Render environment %1, background %2, ground %3")
                           .arg(environment.value(QStringLiteral("preset")).toString(),
                                command.value(QStringLiteral("background"))
                                    .toObject()
                                    .value(QStringLiteral("mode"))
                                    .toString(),
                                !ground.value(QStringLiteral("shadows")).toBool(true) ? QStringLiteral("none")
                                : ground.value(QStringLiteral("reflections")).toBool()
                                    ? QStringLiteral("shadows and reflections")
                                    : QStringLiteral("shadows"))
                    + lightsText(command.value(QStringLiteral("lights")).toArray());
}

void RenderMode::workerFailed(const QString& reason) {
  if (!m_enabled) {
    return;
  }
  m_enabled = false;
  m_ready = false;
  m_frameTimer->stop();
  m_viewer.setRenderedMode(false);
  // The viewport has dropped its completed GPU lease; release the retained
  // old allocation as well when a crashed worker will publish no more frames.
  m_frame = render::Frame();
  if (m_client->incompatible()) {
    showMessage(tr("The renderer cannot be used: %1.").arg(reason), NoticeLevel::Error);
  } else {
    showMessage(tr("The renderer stopped: %1. View › Visual Style › Rendered starts it again.").arg(reason),
                NoticeLevel::Error);
  }
  emit stopped();
}

void RenderMode::scheduleScene() {
  if (m_enabled && !m_documentVisible) {
    // Changed in another design's background tab, where the worker rests:
    // the view's last image shows the design as it was, so a picture of the
    // view (mitcad#6143) draws the bodies until the tab is shown again.
    m_viewer.setRenderedImage(QImage());
  }
  if (!m_enabled || !m_ready || !m_documentVisible || m_scenePending) {
    return;
  }
  m_scenePending = true;
  // The bodies' triangulations are read only while no job computes them.
  m_whenIdle(this, [this] {
    m_scenePending = false;
    sendScene();
  });
}

void RenderMode::sendScene() {
  if (!m_enabled || !m_ready || !m_documentVisible) {
    return;
  }
  // A fixed scene for trying the renderer without a design.
  if (qEnvironmentVariableIntValue("MITCAD_RENDER_TEST_SCENE") == 1) {
    m_client->send({{QStringLiteral("cmd"), QStringLiteral("scene")}, {QStringLiteral("test"), true}});
    return;
  }
  ScopedTiming timing("render scene");
  const std::uint64_t sequence = ++m_scene;
  render::SceneUpdate update;
  std::vector<render::MeshData> fresh; // the meshes the worker does not hold
  std::vector<const Appearance*> looks; // the appearances shown
  QStringList sentFor;
  int meshed = 0;
  Bnd_Box box; // of the bodies as placed
  const std::vector<BodyDisplay> shown = m_viewer.shownBodies();
  for (const BodyDisplay& body : shown) {
    // A nested copy beside the body (mitcad#3698): an id of its own.
    const std::string id = (body.occurrence.empty() ? body.uid : body.uid + "@" + body.occurrence) +
                           (body.nestCopy.empty() ? std::string() : "#" + body.nestCopy);
    const TopoDS_Shape& shape = body.shape->occt();
    // A shape meshed before keeps its hash: an unchanged body, one shown
    // again, another placement or material are not meshed again.
    render::MeshData mesh;
    bool hasMesh = false;
    // A triangulation wound the other way, turned round by meshOf
    // (mitcad#319).
    const auto logTurned = [&id](const render::MeshData& made) {
      if (made.turned > 0) {
        qDebug().noquote() << QStringLiteral("Render mesh %1: %2 of %3 triangles turned to face outwards")
                                  .arg(QString::fromStdString(id))
                                  .arg(made.turned)
                                  .arg(made.indices.size() / 3);
      }
    };
    auto cached = m_shapeMeshes.find(shape);
    if (cached == m_shapeMeshes.end()) {
      ShapeMesh entry;
      mesh = render::meshOf(shape, &entry.middle);
      logTurned(mesh);
      hasMesh = true;
      ++meshed;
      entry.box = render::meshBox(mesh);
      entry.key = mesh.indices.empty() ? std::string() : render::meshKey(mesh);
      entry.bytes = bytesOf(mesh);
      cached = m_shapeMeshes.emplace(shape, entry).first;
    }
    cached->second.used = sequence;
    const std::string key = cached->second.key;
    if (key.empty()) {
      continue; // nothing to render
    }
    auto held = m_workerMeshes.find(key);
    const bool workerHolds = held != m_workerMeshes.end();
    if (held == m_workerMeshes.end()) {
      if (!hasMesh) { // the worker forgot it
        mesh = render::meshOf(shape, &cached->second.middle);
        logTurned(mesh);
        ++meshed;
      }
      held = m_workerMeshes.emplace(key, WorkerMesh{bytesOf(mesh), sequence}).first;
      mesh.name = key;
      fresh.push_back(std::move(mesh));
      sentFor << QString::fromStdString(id);
    }
    held->second.used = sequence;
    render::BodyData entry;
    entry.id = id;
    entry.mesh = key;
    entry.transform = render::placementOf(body.placement.Transformation(), cached->second.middle);
    if (cached->second.box) {
      render::addPlaced(box, *cached->second.box, entry.transform);
    }
    entry.material = render::materialOf(body.appearance);
    // Faces with appearances of their own (mitcad#53).
    std::vector<render::SceneFaces> faces;
    QStringList faceLog;
    looks.push_back(&body.appearance);
    for (const BodyDisplay::FaceLook& look : body.faceLooks) {
      faces.push_back({look.faces, look.appearance});
      looks.push_back(&look.appearance);
      faceLog << QStringLiteral("%1 faces %2")
                     .arg(look.faces.size())
                     .arg(look.appearance.id.isEmpty() ? QStringLiteral("default") : look.appearance.id);
    }
    entry.faces = render::faceMaterialsOf(faces);
    entry.grain = body.grain; // a Build panel's own grain (mitcad#2604)
    // A transparent body (mitcad#1093): its looks with less opacity.
    if (body.transparent) {
      render::seeThrough(entry);
    }
    qDebug().noquote() << QStringLiteral("Render body %1: appearance %2%3")
                              .arg(QString::fromStdString(id),
                                   body.appearance.id.isEmpty() ? QStringLiteral("default") : body.appearance.id,
                                   faceLog.isEmpty() ? QString() : QStringLiteral(", ") + faceLog.join(QStringLiteral(", ")));
    // A material swapped on a body the worker shows (mitcad#319): which
    // body, the looks, and whether its mesh was reused, so that a report of
    // a wrong render can be read from the log.
    const QString look = QStringLiteral("%1 (transmission %2, opacity %3)%4")
                             .arg(body.appearance.id.isEmpty() ? QStringLiteral("default") : body.appearance.id)
                             .arg(double(entry.material.transmission))
                             .arg(double(entry.material.opacity))
                             .arg(faceLog.isEmpty() ? QString() : QStringLiteral(", ") + faceLog.join(QStringLiteral(", ")));
    const auto sent = m_sentLooks.find(id);
    if (sent != m_sentLooks.end() && sent->second != look) {
      qDebug().noquote() << QStringLiteral("Render material swap %1: %2 -> %3; mesh %4")
                                .arg(QString::fromStdString(id), sent->second, look,
                                     workerHolds ? QStringLiteral("reused (the worker holds it)")
                                     : hasMesh  ? QStringLiteral("meshed again")
                                                : QStringLiteral("sent again"));
    }
    m_sentLooks[id] = look;
    update.bodies.push_back(std::move(entry));
  }
  // Decals (mitcad#2244): what the view draws on the faces, as bodies of
  // their own; their meshes sent once, as the bodies' are.
  for (render::DecalBody& decal :
       render::decalBodies(m_viewer.drawnDecals(), m_viewer.drawnDecalImages(), m_dir.path())) {
    auto held = m_workerMeshes.find(decal.body.mesh);
    if (held == m_workerMeshes.end()) {
      held = m_workerMeshes.emplace(decal.body.mesh, WorkerMesh{bytesOf(decal.mesh), sequence}).first;
      sentFor << QString::fromStdString(decal.body.id);
      fresh.push_back(std::move(decal.mesh));
    }
    held->second.used = sequence;
    update.bodies.push_back(std::move(decal.body));
  }
  // Texture images that are missing: the base colour, a map left out
  // (mitcad#314), and a message.
  const QStringList missing = render::missingTextures(looks);
  const QString missingText = missing.join(QStringLiteral("; "));
  if (missingText != m_missingTextures) {
    m_missingTextures = missingText;
    if (!missing.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Render textures not drawn: %1").arg(logname::text(missingText));
      showMessage(tr("Rendering: a texture image is not drawn (%1).").arg(missingText), NoticeLevel::Warning);
    }
  }
  update.released = forgetMeshes();
  // The new meshes in a file of their own: the worker reads it when the
  // command comes, and says so ("scene" event), then it is removed.
  QString path;
  if (!fresh.empty()) {
    path = m_dir.filePath(QStringLiteral("meshes-%1.glb").arg(sequence));
    std::vector<const render::MeshData*> meshes;
    for (const render::MeshData& mesh : fresh) {
      meshes.push_back(&mesh);
    }
    std::string error;
    if (!m_dir.isValid() || !render::writeMeshFile(meshes, QDir::toNativeSeparators(path).toStdString(), error)) {
      qWarning().noquote() << QStringLiteral("Render scene not written: %1")
                                  .arg(logname::text(QString::fromStdString(error)));
      // The worker does not get them: they are sent with the next scene.
      for (const render::MeshData& mesh : fresh) {
        m_workerMeshes.erase(mesh.name);
      }
      return;
    }
    m_meshFiles.emplace(sequence, path);
  }
  // About the group of bodies the camera looks at, where that is far from the
  // design's origin (mitcad#7853). During a navigation the worker renders on
  // with the view it has, about the same place; its end sends the view.
  m_sceneBox = box;
  const bool navigating = !m_lastView.isEmpty() && m_viewer.isNavigating();
  const std::optional<RenderedGroup> group = viewGroup();
  if (!navigating) {
    m_origin = originFor(group);
  }
  QJsonObject command = render::sceneCommand(update, path, m_origin);
  command.insert(QStringLiteral("sequence"), static_cast<qint64>(sequence));
  timing.setDetail(QStringLiteral("%1 bodies, %2 meshes sent, %3 meshed")
                       .arg(update.bodies.size())
                       .arg(fresh.size())
                       .arg(meshed));
  qInfo().noquote() << QStringLiteral("Render scene %1: %2 bodies, %3 meshes sent (%4), %5 meshed, %6 released")
                           .arg(sequence)
                           .arg(update.bodies.size())
                           .arg(fresh.size())
                           .arg(sentFor.isEmpty() ? QStringLiteral("-") : sentFor.join(QStringLiteral(", ")))
                           .arg(meshed)
                           .arg(update.released.size());
  m_client->send(command);
  // The view is rendered anew with it.
  m_framesShown = 0;
  m_viewDone = false;
  m_sceneBodies = std::move(update.bodies);
  m_sceneSent = true;
  sendEnvironment(true); // the ground and the lights, when the origin moved
  // Bodies shown, hidden or moved far away: the view as it is may look at
  // another group now, or at one of another size (mitcad#7852).
  if (!m_lastView.isEmpty() && !navigating &&
      (viewKey(groupFields(group)) != m_lastGroup || m_origin != m_viewOrigin)) {
    sendView();
  }
}

void RenderMode::moveOrigin(const render::Origin& origin) {
  if (origin == m_origin) {
    return;
  }
  m_origin = origin;
  qDebug().noquote() << QStringLiteral("Render scene about %1")
                            .arg(origin == render::Origin{} ? QStringLiteral("the origin")
                                                            : QStringLiteral("a group far away"));
  if (m_sceneSent) {
    render::SceneUpdate update;
    update.bodies.swap(m_sceneBodies);
    QJsonObject command = render::sceneCommand(update, QString(), m_origin);
    command.insert(QStringLiteral("sequence"), static_cast<qint64>(++m_scene));
    m_client->send(command);
    update.bodies.swap(m_sceneBodies);
  }
  sendEnvironment(true);
}

std::vector<std::string> RenderMode::forgetMeshes() {
  // Shapes: only their hashes are kept, but they keep old shapes alive.
  std::vector<std::pair<std::uint64_t, TopoDS_Shape>> unusedShapes;
  for (const auto& [shape, entry] : m_shapeMeshes) {
    if (entry.used != m_scene) {
      unusedShapes.emplace_back(entry.used, shape);
    }
  }
  if (unusedShapes.size() > kKeptShapes) {
    std::sort(unusedShapes.begin(), unusedShapes.end(),
              [](const auto& a, const auto& b) { return a.first < b.first; });
    for (std::size_t i = 0; i + kKeptShapes < unusedShapes.size(); ++i) {
      m_shapeMeshes.erase(unusedShapes[i].second);
    }
  }
  std::vector<std::pair<std::uint64_t, std::string>> unused;
  std::size_t unusedBytes = 0;
  for (const auto& [key, entry] : m_workerMeshes) {
    if (entry.used != m_scene) {
      unused.emplace_back(entry.used, key);
      unusedBytes += entry.bytes;
    }
  }
  std::sort(unused.begin(), unused.end());
  std::vector<std::string> released;
  for (std::size_t i = 0; i < unused.size() && (unused.size() - i > kKeptWorkerMeshes || unusedBytes > kKeptWorkerBytes);
       ++i) {
    const auto held = m_workerMeshes.find(unused[i].second);
    unusedBytes -= held->second.bytes;
    released.push_back(held->first);
    m_workerMeshes.erase(held);
  }
  return released;
}

void RenderMode::sceneApplied(const QJsonObject& event) {
  const auto sequence = static_cast<std::uint64_t>(event.value(QStringLiteral("sequence")).toInteger());
  const auto file = m_meshFiles.find(sequence);
  if (file != m_meshFiles.end()) {
    QFile::remove(file->second);
    m_meshFiles.erase(file);
  }
  qInfo().noquote()
      << QStringLiteral("Render scene %1 applied in %2 ms: received %3; added %4; changed %5; moved %6; removed %7; "
                        "kept %8; meshes %9; instanced %10")
             .arg(sequence)
             .arg(event.value(QStringLiteral("milliseconds")).toDouble(), 0, 'f', 1)
             .arg(joined(event.value(QStringLiteral("received"))), joined(event.value(QStringLiteral("added"))),
                  joined(event.value(QStringLiteral("changed"))), joined(event.value(QStringLiteral("moved"))),
                  joined(event.value(QStringLiteral("removed"))))
             .arg(event.value(QStringLiteral("kept")).toInt())
             .arg(event.value(QStringLiteral("meshes")).toInt())
             .arg(event.value(QStringLiteral("instanced")).toInt());
}

void RenderMode::viewChanged() {
  // While the user navigates, the view shows the bodies shaded and the
  // worker goes on with the view it has; the view the navigation ends at
  // goes to it then (navigationFinished, mitcad#214). Other changes (a fit,
  // a camera set without animation) are single steps: sent at once.
  if (!m_enabled || !m_ready || m_viewer.isNavigating()) {
    return;
  }
  sendView();
}

QJsonObject RenderMode::viewCommand() const {
  const occ::handle<Graphic3d_Camera>& camera = m_viewer.viewCamera();
  const qreal ratio = m_viewer.devicePixelRatioF() * renderScale();
  const int width = qRound(m_viewer.width() * ratio);
  const int height = qRound(m_viewer.height() * ratio);
  const bool perspective = !camera->IsOrthographic();
  const double halfHeight = camera->ViewDimensions().Y() / 2.0;
  return {{QStringLiteral("cmd"), QStringLiteral("view")},
          {QStringLiteral("projection"), perspective ? QStringLiteral("perspective") : QStringLiteral("orthographic")},
          {QStringLiteral("eye"), vector3(camera->Eye().XYZ())},
          {QStringLiteral("target"), vector3(camera->Center().XYZ())},
          {QStringLiteral("up"), vector3(camera->Up().XYZ())},
          {QStringLiteral("half_height"), halfHeight},
          {QStringLiteral("size"), QJsonArray{width, height}}};
}

std::optional<RenderedGroup> RenderMode::viewGroup() const {
  return renderedGroup(*m_viewer.viewCamera(), m_viewer.viewGroups(),
                       m_viewer.height() * m_viewer.devicePixelRatioF());
}

render::Origin RenderMode::originFor(const std::optional<RenderedGroup>& group) const {
  render::Camera camera;
  if (group) {
    render::frameGroup(camera, *group);
  }
  return render::originOf(camera, m_sceneBox);
}

QJsonObject RenderMode::groupFields(const std::optional<RenderedGroup>& group) {
  if (!group) {
    return {};
  }
  return {{QStringLiteral("bounds"), QJsonObject{{QStringLiteral("min"), vector3(group->box.low)},
                                                 {QStringLiteral("max"), vector3(group->box.high)}}},
          {QStringLiteral("eye"), vector3(group->eye)},
          {QStringLiteral("target"), vector3(group->target)}};
}

QString RenderMode::viewKey(const QJsonObject& view) {
  return QString::fromUtf8(QJsonDocument(view).toJson(QJsonDocument::Compact));
}

void RenderMode::sendView() {
  if (!m_enabled || !m_ready || !m_documentVisible) {
    return;
  }
  QJsonObject view = viewCommand();
  const QString key = viewKey(view);
  const std::optional<RenderedGroup> looked = viewGroup();
  const QJsonObject group = groupFields(looked);
  const QString groupKey = viewKey(group);
  moveOrigin(originFor(looked));
  const bool sent = key == m_lastView && groupKey == m_lastGroup && m_origin == m_viewOrigin;
  if (sent && !m_viewResend) {
    // The camera came back to the view the worker renders (a click, a
    // navigation that ended where it began): its frame again, if the view
    // dropped it.
    if (!m_viewer.showsRenderedImage()) {
      displayFrame();
    }
    return;
  }
  // A new worker of the camera and size the view still shows the last
  // frame of (after an output render's rest, mitcad#5741): that frame stays
  // until the new worker's first one comes.
  const bool keepFrame = m_viewResend && sent && m_viewer.showsRenderedImage();
  m_viewResend = false;
  m_lastView = key;
  m_lastGroup = groupKey;
  for (auto it = group.constBegin(); it != group.constEnd(); ++it) {
    view.insert(it.key(), it.value());
  }
  view = render::viewAbout(view, m_origin);
  m_viewOrigin = m_origin;
  view.insert(QStringLiteral("sequence"), static_cast<qint64>(++m_view));
  const QJsonArray size = view.value(QStringLiteral("size")).toArray();
  const int width = size.at(0).toInt();
  const int height = size.at(1).toInt();
  m_client->reserve(width, height);
  m_client->send(view);
  // A frame of the view before that still waits is not shown.
  if (m_frameTimer->isActive()) {
    m_frameTimer->stop();
    m_client->passFrame();
  }
  m_framesShown = 0;
  m_viewDone = false;
  // The last frame shows another camera: the bodies are drawn until the
  // first frame of this one comes.
  if (!keepFrame) {
    m_viewer.setRenderedImage(QImage());
  }
  m_sinceView.start();
  m_firstFrameLogged = false;
  m_firstDenoisedLogged = false;
  qDebug().noquote() << QStringLiteral("Render view %1: %2 %3 x %4").arg(m_view).arg(view.value(QStringLiteral("projection")).toString()).arg(width).arg(height);
}

void RenderMode::frameArrived() {
  if (m_frameTimer->isActive()) {
    return; // the newest one is shown when its time comes
  }
  const qint64 wait =
      m_viewDone || !m_sinceFrame.isValid()
          ? 0
          : render::frameWaitMs(m_framesShown, m_frameShowMs + m_viewer.sceneFrameMs(), m_sinceFrame.elapsed());
  if (wait > 0) {
    m_frameTimer->start(static_cast<int>(wait));
    return;
  }
  showFrame();
}

void RenderMode::showFrame() {
  QElapsedTimer showing;
  showing.start();
  ScopedTiming delivery("render delivery");
  render::Frame frame;
  if (!m_enabled || !m_documentVisible || !m_client->takeFrame(frame)) {
    return;
  }
  // A frame of an older camera or size would not fit the view.
  if (frame.info.view != m_view) {
    return;
  }
  const auto width = static_cast<int>(frame.info.width);
  const auto height = static_cast<int>(frame.info.height);
  if (timingLogged()) {
    delivery.setDetail(QStringLiteral("view %1 samples %2 %3x%4 denoised %5")
                           .arg(frame.info.view).arg(frame.info.samples).arg(width).arg(height)
                           .arg(frame.info.denoised));
  }
  if (frame.info.denoised != 0 && !m_firstDenoisedLogged) {
    m_firstDenoisedLogged = true;
    qInfo().noquote() << QStringLiteral("Render view %1: first denoised frame (%2 x %3, %4 samples) after %5 ms")
                             .arg(m_view)
                             .arg(width)
                             .arg(height)
                             .arg(frame.info.samples)
                             .arg(m_sinceView.elapsed());
  }
  if (!m_firstFrameLogged) {
    m_firstFrameLogged = true;
    qInfo().noquote() << QStringLiteral("Render view %1: first frame (%2 x %3) after %4 ms")
                             .arg(m_view)
                             .arg(width)
                             .arg(height)
                             .arg(m_sinceView.elapsed());
  }
  m_frame = std::move(frame);
  if (!displayFrame()) {
    return; // the camera has moved on: not shown
  }
  emit frameShown(width, height, static_cast<int>(m_frame.info.samples), renderSamples());
  // What the frame covers, in the view's logical pixels (UI tests compare
  // it with the shaded view).
  ScopedTiming diagnostics("render diagnostics");
  const QRect covered = render::coverage(m_frame.lightPixels(), width, height);
  const double scaleX = static_cast<double>(m_viewer.width()) / width;
  const double scaleY = static_cast<double>(m_viewer.height()) / height;
  qDebug().noquote() << QStringLiteral("Render frame view %1 %2x%3 samples %4%5 covers %6,%7 %8,%9")
                            .arg(m_frame.info.view)
                            .arg(width)
                            .arg(height)
                            .arg(m_frame.info.samples)
                            .arg(m_frame.info.denoised != 0 ? QStringLiteral(" denoised") : QString())
                            .arg(qRound(covered.left() * scaleX))
                            .arg(qRound(covered.top() * scaleY))
                            .arg(qRound((covered.right() + 1) * scaleX))
                            .arg(qRound((covered.bottom() + 1) * scaleY));
  // How bright what it covers is (UI tests tell a body rendered black from
  // one lit, mitcad#319), and how much that is, in the view's logical pixels
  // too: the same at every MITCAD_RENDER_SCALE (mitcad#7903).
  int opaque = 0;
  const double brightness = render::coveredBrightness(m_frame.lightPixels(), width, height, &opaque);
  qDebug().noquote() << QStringLiteral("Render brightness view %1 samples %2: %3 over %4 pixels")
                            .arg(m_frame.info.view)
                            .arg(m_frame.info.samples)
                            .arg(brightness, 0, 'f', 3)
                            .arg(qRound(opaque * scaleX * scaleY));
  if (timingLogged()) {
    diagnostics.setDetail(QStringLiteral("view %1 samples %2 %3x%4 denoised %5")
                              .arg(m_frame.info.view).arg(m_frame.info.samples).arg(width).arg(height)
                              .arg(m_frame.info.denoised));
  }
  ++m_framesShown;
  m_frameShowMs = showing.elapsed();
  m_sinceFrame.start();
}

bool RenderMode::displayFrame() {
  if (!m_enabled || m_frame.empty() || m_frame.info.view != m_view) {
    return false;
  }
  // The camera has moved since the view was sent (a navigation goes on):
  // the frame no longer fits the view.
  if (viewKey(viewCommand()) != m_lastView) {
    return false;
  }
  // The view's own background, or the settings' colour; a frame of the
  // environment covers it all.
  QColor top;
  QColor bottom;
  const QJsonObject background = m_settings.value(QStringLiteral("background")).toObject();
  if (background.value(QStringLiteral("mode")).toString() == QLatin1String("color")) {
    top = bottom = srgbOf(background.value(QStringLiteral("color")));
  } else {
    m_viewer.backgroundColors(top, bottom);
  }
  QString detail;
  if (timingLogged()) {
    detail = QStringLiteral("view %1 samples %2 %3x%4 denoised %5")
                 .arg(m_frame.info.view).arg(m_frame.info.samples).arg(m_frame.info.width)
                 .arg(m_frame.info.height).arg(m_frame.info.denoised);
  }
#ifdef __APPLE__
  if (m_frame.surface) {
    ScopedTiming display("render surface display");
    display.setDetail(detail);
    m_viewer.setRenderedSurface(m_frame.surface, m_frame.info, top, bottom, m_look);
    return true;
  }
#endif
  ScopedTiming conversion("render convert");
  const QImage image = render::displayImage(m_frame.lightPixels(), static_cast<int>(m_frame.info.width),
                                                 static_cast<int>(m_frame.info.height), top, bottom, m_look,
                                                 m_frame.catcherPixels());
  conversion.setDetail(detail);
  conversion.finish();
  m_viewer.setRenderedImage(image, detail);
  return true;
}

void RenderMode::showMessage(const QString& text, NoticeLevel level) {
  qWarning().noquote() << QStringLiteral("View message: %1").arg(logname::text(text));
  // Its level as every surface logs it (mitcad#1051).
  qDebug().noquote() << QStringLiteral("View message level: %1").arg(noticeLevelName(level));
  if (!m_message) {
    m_message = new QLabel(&m_viewer);
    m_message->setObjectName(QStringLiteral("renderMessage"));
    m_message->setWordWrap(true);
    m_message->setTextFormat(Qt::RichText);
  }
  // One presentation per level (docs/ui-conventions.md "Messages and
  // severity"): the level's badge before the text and its colour around
  // it, over the view's dark card.
  const QColor accent = noticeColor(level, m_viewer.palette());
  m_message->setStyleSheet(QStringLiteral("QLabel { background: rgba(40, 40, 40, 210); color: white; "
                                          "border: 1px solid %1; border-radius: 6px; padding: 8px 12px; }")
                               .arg(isProblem(level) ? accent.name() : QStringLiteral("transparent")));
  m_message->setProperty("noticeLevel", noticeLevelName(level));
  const QString badge = noticeIconHtml(level);
  const QString escaped = text.toHtmlEscaped();
  m_message->setText(badge.isEmpty() ? escaped : QStringLiteral("%1&nbsp;%2").arg(badge, escaped));
  m_messageTimer->setInterval(noticeTimeout(level));
  m_message->show();
  m_message->raise();
  m_messageLogged.clear(); // each message logs its place
  placeMessage();
  m_messageTimer->start();
}

void RenderMode::placeMessage() {
  if (!m_message || m_message->isHidden()) {
    return;
  }
  // The view's banner (made by the main window after this mode): watched
  // once found, for its coming, going and moving.
  if (!m_banner) {
    m_banner = m_viewer.findChild<QWidget*>(QStringLiteral("modeBanner"), Qt::FindDirectChildrenOnly);
    if (m_banner) {
      m_bannerFilter.install(m_banner);
    }
  }
  // What shows over the view's top already: the banner, and below it a
  // command's view hint; the message goes below them (mitcad#3054).
  QRectF above = m_banner && m_banner->isVisible() ? QRectF(m_banner->geometry()) : QRectF();
  for (ManipulatorOverlay* overlay : m_viewer.findChildren<ManipulatorOverlay*>(Qt::FindDirectChildrenOnly)) {
    connect(overlay, &ManipulatorOverlay::hintMoved, this, &RenderMode::placeMessage, Qt::UniqueConnection);
    // An overlay that goes takes its hint along.
    connect(overlay, &QObject::destroyed, this, &RenderMode::placeMessage,
            static_cast<Qt::ConnectionType>(Qt::QueuedConnection | Qt::UniqueConnection));
    const QRectF hint = overlay->shownHint();
    if (!hint.isEmpty()) {
      above = above.isEmpty() ? hint : above.united(hint);
    }
  }
  // Its width first (the room between the side insets, at most
  // kMessageWidth); its height follows from the wrapped text.
  // Below a cube moved to the view's top (mitcad#3347).
  const QRectF room =
      belowMovedCube(viewHintRect(QSizeF(m_viewer.size()), m_viewer.overlayInsets(), above, QSizeF(kMessageWidth, 0.0)),
                     QRectF(m_viewer.movedCubeArea()));
  const int width = std::max(1, static_cast<int>(room.width()));
  m_message->setFixedWidth(width);
  m_message->adjustSize();
  m_message->move(qRound(room.left()), qRound(room.top()));
  m_message->raise();
  if (!uiPlacesLogged()) {
    return;
  }
  // Where it is in the window, for UI tests: below the cards over the
  // view's top.
  const QRect rect = m_message->geometry();
  const QPoint at = m_viewer.mapTo(m_viewer.window(), rect.topLeft());
  const QString place =
      QStringLiteral("View message at %1,%2 %3x%4").arg(at.x()).arg(at.y()).arg(rect.width()).arg(rect.height());
  if (place != m_messageLogged) {
    m_messageLogged = place;
    qDebug().noquote() << place;
  }
}

bool RenderMode::eventFilter(QObject* watched, QEvent* event) {
  const bool shown = m_message && !m_message->isHidden();
  if (shown && m_banner && watched == m_banner.data()) {
    // The view's banner came, went or moved: the message keeps below it.
    switch (event->type()) {
    case QEvent::Show:
    case QEvent::Hide:
    case QEvent::Move:
    case QEvent::Resize:
      placeMessage();
      break;
    default:
      break;
    }
  } else if (shown && watched == &m_viewer) {
    if (event->type() == QEvent::Resize) {
      placeMessage();
    } else if (event->type() == QEvent::ChildAdded) {
      // A command's overlay is made: once it is whole, the message keeps
      // below its hint.
      QTimer::singleShot(0, this, &RenderMode::placeMessage);
    }
  }
  return QObject::eventFilter(watched, event);
}

} // namespace mitcad
