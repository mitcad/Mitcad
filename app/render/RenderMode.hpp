// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <map>
#include <optional>
#include <string>
#include <unordered_map>
#include <vector>

#include <QElapsedTimer>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QTemporaryDir>

#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_XYZ.hxx>

class QJsonObject;
#include "framework/EventFilterGuard.hpp"
#include "framework/NoticeLevel.hpp"
#include "render/RenderClient.hpp"
#include "render/RenderImage.hpp"
#include "render/RenderScene.hpp"
#include "view/FarGroups.hpp"

class QEvent;
class QLabel;
class QTimer;
class QWidget;

namespace mitcad {

class OcctViewer;


// View > Rendered (docs/rendering.md): the 3D view shows the render
// worker's progressively refined image of the visible bodies instead of
// drawing them. The worker follows the view's camera and size; the bodies
// go to it whenever they change, while the model is idle, as a scene
// update (docs/rendering.md, "Scene updates"): every body by id with its
// mesh's content hash, placement and material, and only the meshes the
// worker does not hold yet. If the worker dies, the view says so and the
// mode ends.
class RenderMode : public QObject {
  Q_OBJECT

public:
  // `whenIdle` runs a call once no job computes the model (the scene is
  // read from the bodies' triangulations).
  RenderMode(OcctViewer& viewer, std::function<void(QObject*, std::function<void()>)> whenIdle,
             QObject* parent = nullptr);
  ~RenderMode() override;

  void setEnabled(bool enabled);
  void setDocumentVisible(bool visible);
  bool isEnabled() const { return m_enabled; }
  // Pause live / Resume of the Render workspace (mitcad#2013): the worker
  // stops refining (its "pause") and the last frame stays; resumed, it
  // renders on. Logged as "Rendered view paused" and "Rendered view
  // resumed".
  void setPaused(bool paused);
  bool isPaused() const { return m_paused; }
  // An output render runs (mitcad#5741: Render Image, the Render
  // workspace's Render and Render All Shots, Export Turntable's rendered
  // frames): the live view rests while any `holder` asks it to. Its worker
  // stops, so that the output render has the render device, its memory and
  // the processor to itself; the last frame stays shown, and camera, size,
  // scene and environment changes meanwhile reach no worker. Once the last
  // holder lets go (or is destroyed), a worker starts again (with Pause on,
  // at Resume) and gets the view, the scene and the environment of then.
  // Logged as "Rendered view rests during an output render: …" and
  // "Rendered view rests no longer…".
  void rest(const QObject* holder, bool resting);
  bool isResting() const { return !m_restHolders.empty(); }
  // The samples a view is refined to (MITCAD_RENDER_SAMPLES, else 64).
  static int liveSamples();

  // The document's render settings (the model's `render_settings` query,
  // mitcad#47) and the folder of its file (relative image paths are in
  // it; empty for an unsaved one). The environment, the background's
  // visibility and the ground go to the worker, which renders again; the
  // exposure, the view transform and the background colour change only
  // how the last frame is shown.
  void setSettings(const QJsonObject& settings, const QString& documentFolder);
  // Shows the last frame anew (the view's background changed).
  void redisplay() { displayFrame(); }
  // The render device's choice in Preferences changed (mitcad#50): a
  // running worker starts again on it.
  void deviceChanged();
  // The render worker's choice in Preferences changed (mitcad#1332): a
  // running worker starts again as the chosen one.
  void workerChanged();
  // The device the worker renders on as Preferences names it ("CPU:
  // <name>", or the GPU's label; mitcad#5527); empty until a worker was
  // ready.
  QString deviceInUse() const { return m_client->deviceChoiceText(); }

signals:
  // The mode ended by itself (the worker died).
  void stopped();
  // A frame shows in the view (mitcad#2013: the Render workspace's live
  // line): its size in pixels, its samples of `total`.
  void frameShown(int width, int height, int samples, int total);
  // The picked render worker gave way to the shipped one (mitcad#1332):
  // a message for the status bar.
  void workerFallback(const QString& text);
  // The device in use is known or changed (deviceInUse, mitcad#5527).
  void deviceInUseChanged();

protected:
  // The view's size and new children, and the view's banner coming, going
  // or moving: the message keeps its place (placeMessage, mitcad#3054).
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void workerReady(const QString& renderer);
  void workerFailed(const QString& reason);
  // Starts the worker a rest stopped or kept from starting, once nothing
  // holds the rest and Pause is off (rest, setPaused).
  void wake();
  // The bodies changed: a new scene once the model is idle.
  void scheduleScene();
  void sendScene();
  // The worker applied a scene: logs what changed, removes its mesh file.
  void sceneApplied(const QJsonObject& event);
  // Forgets the meshes of shapes and in the worker that the last scenes
  // did not use, beyond kKept* (oldest first); returns the worker's.
  std::vector<std::string> forgetMeshes();
  // Sends the view when the camera or the size changed, once a navigation
  // of the view has ended (OcctViewer::isNavigating, mitcad#214).
  void viewChanged();
  void sendView();
  // The "view" command for the camera and size of now, and its key.
  QJsonObject viewCommand() const;
  static QString viewKey(const QJsonObject& view);
  // The group of bodies the camera looks at, where the design is in groups
  // absurdly far apart (renderedGroup, mitcad#7852), and what the worker's
  // "view" says of it: the group's box, "bounds", and the camera's eye and
  // target beside it; empty with one group.
  std::optional<RenderedGroup> viewGroup() const;
  static QJsonObject groupFields(const std::optional<RenderedGroup>& group);
  // The place the render is made about while the camera looks at `group`
  // (mitcad#7853): its middle, or with one group that of all bodies sent,
  // where that is far from the design's origin.
  render::Origin originFor(const std::optional<RenderedGroup>& group) const;
  // Has the worker render about `origin`: the bodies it was sent placed anew
  // (no mesh goes again), and the environment. The view follows (sendView).
  void moveOrigin(const render::Origin& origin);
  // A frame waits at the client: shown at once, or a little later where
  // showing it costs much (render/FramePace.hpp, mitcad#7903).
  void frameArrived();
  void showFrame();
  // Shows m_frame with the settings' look over the background they ask for,
  // when it is of the view and the camera has not moved since; says whether.
  bool displayFrame();
  // The worker's "environment" command for the settings.
  QJsonObject environmentCommand() const;
  // `moved`: the same settings, about another origin.
  void sendEnvironment(bool moved = false);
  // A message over the view at its level (mitcad#1051): the level's badge
  // and colour, shown for the level's time.
  void showMessage(const QString& text, NoticeLevel level);
  // Places the message while it shows where a command's view hint goes
  // (viewHintRect, mitcad#3054): below the cards floating over the view's
  // top (the overlay insets; 16 px from the view's top in the Docked
  // layout), centred between the side insets, and below the view's banner
  // and a command's view hint when they show. Logs "View message at x,y
  // WxH" (in the window) when its place changed.
  void placeMessage();

  OcctViewer& m_viewer;
  std::function<void(QObject*, std::function<void()>)> m_whenIdle;
  render::RenderClient* m_client;
  QTemporaryDir m_dir;
  QPointer<QLabel> m_message;
  QTimer* m_messageTimer;
  QString m_messageLogged; // "View message at x,y WxH", last logged
  // The view (its size, its new children: a command's overlay with a view
  // hint) and its banner (ModeBanner, "modeBanner"), watched while a
  // message shows.
  EventFilterGuard m_viewerFilter{this};
  EventFilterGuard m_bannerFilter{this};
  QPointer<QWidget> m_banner;
  bool m_enabled = false;
  bool m_documentVisible = true;
  bool m_paused = false; // Pause live (mitcad#2013)
  // The holders of a rest (mitcad#5741) with their "destroyed" connection,
  // whether a rest stopped the worker (or kept it from starting) and it
  // waits to start, and whether a new worker gets the view even when the
  // camera and size are the last ones sent.
  std::map<const QObject*, QMetaObject::Connection> m_restHolders;
  bool m_held = false;
  bool m_viewResend = false;
  bool m_ready = false;
  bool m_scenePending = false;
  // Scene updates: their sequence number, the mesh files the worker has not
  // read yet, the content hash of each shape's mesh (so that an unchanged
  // body is not meshed again), and the meshes the worker holds.
  struct ShapeEqual {
    bool operator()(const TopoDS_Shape& a, const TopoDS_Shape& b) const { return a.IsEqual(b); }
  };
  struct ShapeMesh {
    std::string key; // empty: no triangles
    std::size_t bytes = 0;
    std::uint64_t used = 0; // the last scene that showed it
    gp_XYZ middle;          // the place the mesh is made about (render::meshOf)
    std::optional<render::ViewBounds> box; // of the mesh
  };
  struct WorkerMesh {
    std::size_t bytes = 0;
    std::uint64_t used = 0;
  };
  std::uint64_t m_scene = 0;
  std::map<std::uint64_t, QString> m_meshFiles;
  std::unordered_map<TopoDS_Shape, ShapeMesh, std::hash<TopoDS_Shape>, ShapeEqual> m_shapeMeshes;
  std::map<std::string, WorkerMesh> m_workerMeshes;
  // The bodies the worker was last sent, where the design has them, and
  // their box (without the decals); and the place the render is made about,
  // now and when the last view was sent (mitcad#7853).
  std::vector<render::BodyData> m_sceneBodies;
  Bnd_Box m_sceneBox;
  bool m_sceneSent = false; // to the worker that runs
  render::Origin m_origin{};
  render::Origin m_viewOrigin{};
  QString m_lastView;      // the camera and size last sent
  QString m_lastGroup;     // the group's fields sent with them
  std::uint64_t m_view = 0; // its sequence number
  QElapsedTimer m_sinceView; // since it was sent
  // The pace of a view's frames (frameArrived, mitcad#7903): how many of it
  // are shown, what showing the last one took (ms, without the view's own
  // drawing), when that was, whether its last one is out, and the time a
  // waiting frame is shown at.
  int m_framesShown = 0;
  qint64 m_frameShowMs = 0;
  QElapsedTimer m_sinceFrame;
  bool m_viewDone = false;
  QTimer* m_frameTimer;
  bool m_firstFrameLogged = false;
  bool m_firstDenoisedLogged = false;
  QJsonObject m_settings;   // the document's render settings
  QString m_documentFolder;
  QString m_sentEnvironment; // the last "environment" command sent
  QString m_missingTextures; // the textures last said to be missing
  // Each body's look last sent (its appearance and its faces'), by its id:
  // a change is logged as a material swap (mitcad#319).
  std::map<std::string, QString> m_sentLooks;
  render::Look m_look;
  render::Frame m_frame; // the last frame shown, for a new look
};

} // namespace mitcad
