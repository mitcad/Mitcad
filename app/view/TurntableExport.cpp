// SPDX-License-Identifier: MIT
// File › Export Turntable (mitcad#2523; app/COMMANDS.md "Export
// Turntable"): the camera turned about an axis through the model, a frame
// per step, as PNG frames and an MP4 or WebM video made of them by the
// FFmpeg program. The frames come from the view rendered offscreen
// through the turned camera (OcctViewer::snapshotFrom, the view's visual
// style), or from the render worker (Rendered, and the view's style while
// the view shows a rendered picture, mitcad#4886: one final render a frame,
// the scene written once). The progress dialog keeps the design as it is
// until the frames are done; Cancel stops at the next frame or ends the
// encoding. An exploded view or a motion study played in the frames
// (mitcad#3840, view/TurntableAnimation.hpp) poses the shown bodies before
// each frame through the window (TurntableContentHost; a rendered frame's
// scene written again from the posed bodies, their meshes as they are),
// optionally framed to follow the parts, and the design is shown as it
// was once the export ends.
#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <QColor>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QProcess>
#include <QProgressDialog>
#include <QTemporaryDir>
#include <QTimer>
#include <QtLogging>

#include <Bnd_Box.hxx>
#include <gp.hxx>

#include "../browser/DocumentHost.hpp"
#include "../framework/DialogFolders.hpp"
#include "../mcp/LogNames.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderClient.hpp"
#include "render/RenderDevice.hpp"
#include "render/RenderMode.hpp"
#include "render/ShownScene.hpp"
#include "view/FarGroups.hpp"
#include "view/Turntable.hpp"
#include "view/TurntableAnimation.hpp"
#include "view/TurntableDialog.hpp"
#include "ViewController.hpp"

namespace mitcad {
namespace {

QString vectorText(const gp_XYZ& v, int decimals) {
  return QStringLiteral("(%1, %2, %3)")
      .arg(QString::number(v.X(), 'f', decimals), QString::number(v.Y(), 'f', decimals),
           QString::number(v.Z(), 'f', decimals));
}

// The design's revision and modified state, logged before and after an
// animation's export (mitcad#3840: the export changes neither).
void logAnimationRevision(DocumentHost& host, const QString& when) {
  QJsonObject document;
  try {
    document = host.model().queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Turntable animation: the design was not read: %1")
                                .arg(logname::text(QString::fromUtf8(error.what())));
    return;
  }
  qInfo().noquote() << QStringLiteral("Turntable animation: design revision %1, %2, %3")
                           .arg(document.value(QStringLiteral("revision")).toVariant().toString(),
                                document.value(QStringLiteral("modified")).toBool() ? QStringLiteral("modified")
                                                                                    : QStringLiteral("unmodified"),
                                when);
}

// A turntable's frames and video, after the dialog, step by step on the
// event loop; deletes itself when it ends.
class TurntableJob : public QObject {
public:
  // With `ended` set, the job is the dialog's Preview (mitcad#5433): the
  // same frames' cameras and poses put on the 3D view at the frame rate
  // instead of written, in the view's style, and `ended` called at its end.
  TurntableJob(OcctViewer& viewer, DocumentHost& host, QWidget* window, TurntableChoice choice, const gp_Ax1& axis,
               occ::handle<Graphic3d_Camera> start, TurntableContentHost content,
               TurntablePreviewEnded ended = TurntablePreviewEnded())
      : QObject(window), m_viewer(viewer), m_host(host), m_window(window), m_choice(std::move(choice)), m_axis(axis),
        m_start(std::move(start)), m_step(turntableStep(m_choice.angle, m_choice.frames)), m_content(std::move(content)),
        m_played(m_choice.animate != TurntableAnimate::Camera),
        m_aspect(static_cast<double>(m_choice.size.width()) / std::max(1, m_choice.size.height())),
        m_preview(static_cast<bool>(ended)), m_ended(std::move(ended)) {
    if (m_preview) {
      m_choice.rendered = false; // previewed in the view's style, no render a frame
    }
  }

  // The Preview stopped (Esc, Stop Preview, the dialog closed): the camera
  // back at its start, the design as it was.
  void stopPreview(const QString& why) {
    if (m_done || !m_preview) {
      return;
    }
    m_stopped = why;
    finish();
  }

  // The live rendered view, which rests while the frames are rendered
  // (mitcad#5741); null when there is none.
  void setLiveView(RenderMode* live) { m_liveView = live; }

  void run() {
    if (m_preview) {
      runPreview();
      return;
    }
    m_folder = m_choice.framesFolder;
    if (m_folder.isEmpty()) {
      m_temporary = std::make_unique<QTemporaryDir>();
      if (!m_temporary->isValid()) {
        fail(QObject::tr("Could not export the turntable: no temporary folder (%1).").arg(m_temporary->errorString()),
             QStringLiteral("no temporary folder: %1").arg(m_temporary->errorString()));
        return;
      }
      m_folder = m_temporary->path();
    } else if (!QDir().mkpath(m_folder)) {
      fail(QObject::tr("Could not export the turntable: the folder %1 cannot be made.").arg(QDir::toNativeSeparators(m_folder)),
           QStringLiteral("the folder %1 cannot be made").arg(m_folder));
      return;
    }
    // Frames of an earlier export after the last one of this one (the
    // dialog asked before replacing them).
    if (!m_choice.framesFolder.isEmpty()) {
      const QDir folder(m_folder);
      for (const QString& name : folder.entryList({QStringLiteral("frame-*.png")}, QDir::Files)) {
        bool number = false;
        const int index = name.mid(6, name.size() - 10).toInt(&number);
        if (number && index > m_choice.frames && name == turntableFrameName(index)) {
          QFile::remove(folder.filePath(name));
        }
      }
    }
    const bool video = turntableHasVideo(m_choice.output);
    m_progress = new QProgressDialog(QObject::tr("Making the frames…"), QObject::tr("Cancel"), 0, m_choice.frames + (video ? 1 : 0),
                                     m_window);
    m_progress->setObjectName(QStringLiteral("turntableProgress"));
    m_progress->setWindowTitle(QObject::tr("Export Turntable"));
    m_progress->setWindowModality(Qt::WindowModal);
    m_progress->setAutoClose(false);
    m_progress->setAutoReset(false);
    m_progress->setMinimumDuration(0);
    m_progress->setValue(0);
    connect(m_progress, &QProgressDialog::canceled, this, [this] { cancel(); });
    qInfo().noquote() << QStringLiteral("Turntable started: %1 frames of %2 deg about %3 through %4 along %5, step %6 "
                                        "deg, %7 x %8, %9")
                             .arg(m_choice.frames)
                             .arg(m_choice.angle)
                             .arg(m_choice.axis, vectorText(m_axis.Location().XYZ(), 3),
                                  vectorText(m_axis.Direction().XYZ(), 4), QString::number(m_step, 'f', 4))
                             .arg(m_choice.size.width())
                             .arg(m_choice.size.height())
                             .arg(m_choice.rendered ? QStringLiteral("rendered") : QStringLiteral("view style"));
    if (m_played) {
      if (!m_content.pose || !m_content.restore) {
        fail(QObject::tr("Could not export the animation: the design cannot be posed here."),
             QStringLiteral("no pose of the design"));
        return;
      }
      const bool study = m_choice.animate == TurntableAnimate::Study;
      qInfo().noquote() << QStringLiteral("Turntable animation: %1 %2 from %3 to %4, %5 frames, camera turn %6, framing %7")
                               .arg(turntableAnimateKey(m_choice.animate), m_choice.content,
                                    timeText(m_choice.from, study), timeText(m_choice.to, study))
                               .arg(m_choice.frames)
                               .arg(m_choice.turn ? QStringLiteral("on") : QStringLiteral("off"),
                                    m_choice.followParts ? QStringLiteral("follow the parts") : QStringLiteral("view"));
      logAnimationRevision(m_host, QStringLiteral("before the export"));
    }
    if (m_choice.rendered && !prepareRender()) {
      return;
    }
    // The rendered frames have the render device to themselves: the live
    // rendered view rests until the export ends (mitcad#5741).
    if (m_choice.rendered && m_liveView) {
      m_liveView->rest(this, true);
    }
    next();
  }

private:
  QString framePath(int index) const { return QDir(m_folder).filePath(turntableFrameName(index)); }

  // The Preview (mitcad#5433): no files, no progress window (the dialog
  // stays open and Esc or Stop Preview stops it); the view a navigation
  // while it plays.
  void runPreview() {
    qInfo().noquote() << QStringLiteral("Turntable preview started: %1 frames of %2 deg about %3 through %4 along %5, "
                                        "step %6 deg, at %7 fps, view style")
                             .arg(m_choice.frames)
                             .arg(m_choice.angle)
                             .arg(m_choice.axis, vectorText(m_axis.Location().XYZ(), 3),
                                  vectorText(m_axis.Direction().XYZ(), 4), QString::number(m_step, 'f', 4))
                             .arg(m_choice.fps);
    if (m_played) {
      if (!m_content.pose || !m_content.restore) {
        fail(QObject::tr("Could not preview the animation: the design cannot be posed here."),
             QStringLiteral("no pose of the design"));
        return;
      }
      const bool study = m_choice.animate == TurntableAnimate::Study;
      qInfo().noquote() << QStringLiteral("Turntable preview animation: %1 %2 from %3 to %4, %5 frames, camera turn %6, "
                                          "framing %7")
                               .arg(turntableAnimateKey(m_choice.animate), m_choice.content,
                                    timeText(m_choice.from, study), timeText(m_choice.to, study))
                               .arg(m_choice.frames)
                               .arg(m_choice.turn ? QStringLiteral("on") : QStringLiteral("off"),
                                    m_choice.followParts ? QStringLiteral("follow the parts") : QStringLiteral("view"));
      logAnimationRevision(m_host, QStringLiteral("before the preview"));
    }
    m_viewer.beginTurntablePreview();
    m_viewing = true;
    next();
  }

  // The next frame, once the model is idle (the Preview's at its time
  // from the first frame shown).
  void next() {
    if (m_done) {
      return;
    }
    int wait = 0;
    if (m_preview && m_frame > 0 && m_clock.isValid() && m_choice.fps > 0.0) {
      const qint64 due = std::llround(m_frame * 1000.0 / m_choice.fps);
      wait = static_cast<int>(std::clamp<qint64>(due - m_clock.elapsed(), 0, 60000));
    }
    if (m_frame >= m_choice.frames) {
      if (m_preview) {
        // The last frame shown for its time too.
        QTimer::singleShot(wait, this, [this] {
          if (!m_done) {
            finish();
          }
        });
      } else {
        framesDone();
      }
      return;
    }
    QTimer::singleShot(wait, this, [this] {
      m_host.whenIdle(this, [this] {
        if (m_done) {
          return;
        }
        if (m_played && m_choice.followParts && m_framings.empty()) {
          framingStep();
          return;
        }
        if (m_played && !poseFrame()) {
          return;
        }
        if (m_preview) {
          previewFrame();
        } else if (m_choice.rendered) {
          renderFrame();
        } else {
          viewFrame();
        }
      });
    });
  }

  occ::handle<Graphic3d_Camera> cameraOf(int frame) const {
    const occ::handle<Graphic3d_Camera> turned = turntableCamera(m_start, m_axis, frame * m_step);
    if (frame < 0 || static_cast<std::size_t>(frame) >= m_framings.size()) {
      return turned;
    }
    return turntableFramed(turned, m_framings[static_cast<std::size_t>(frame)], m_aspect);
  }

  // An exploded view's seconds or a study's step, for the log.
  static QString timeText(double time, bool study) {
    return study ? QStringLiteral("step %1").arg(QString::number(time, 'f', 2))
                 : QStringLiteral("%1 s").arg(QString::number(time, 'f', 2));
  }

  double timeOf(int frame) const { return turntableContentTime(m_choice.from, m_choice.to, frame, m_choice.frames); }

  // The shown bodies posed by the exploded view or the study at `time`
  // (for frame `frame` from 0, said in a failure).
  bool pose(double time, double previous, int frame) {
    m_posed = true;
    QString error;
    if (!m_content.pose(m_choice.animate, m_choice.content, time, previous, &error)) {
      const bool study = m_choice.animate == TurntableAnimate::Study;
      fail((m_preview ? QObject::tr("Could not preview the animation at frame %1: %2")
                      : QObject::tr("Could not export the animation at frame %1: %2"))
               .arg(frame + 1)
               .arg(error),
           QStringLiteral("%1 %2 not posed at %3: %4")
               .arg(turntableAnimateKey(m_choice.animate), m_choice.content, timeText(time, study), error));
      return false;
    }
    return true;
  }

  // Follow the parts (mitcad#4581), before the first frame, one pose an
  // idle turn: the bodies posed at each place an exploded view is fitted
  // at (the span's ends and its step ends between, turntableFitPlaces),
  // then at every frame in the frames' order as the export poses them (a
  // study along its steps from the frame before, a contact stopping it as
  // it would; its fits every kTurntableFitEvery frames from these poses),
  // each frame's bodies box kept; then each frame's framing
  // (finishFraming).
  void framingStep() {
    const bool study = m_choice.animate == TurntableAnimate::Study;
    if (m_framingStep == 0) {
      std::vector<double> marks;
      if (!study && m_content.explodeViews) {
        for (const TurntableContentItem& item : m_content.explodeViews()) {
          if (item.name == m_choice.content) {
            marks = item.marks;
          }
        }
      }
      m_fitPlaces = turntableFitPlaces(m_choice.animate, m_choice.from, m_choice.to, m_choice.frames, marks);
      if (m_progress) {
        m_progress->setLabelText(QObject::tr("Framing the parts…"));
      }
    }
    const int placed = study ? 0 : static_cast<int>(m_fitPlaces.size());
    if (m_framingStep < placed) {
      const TurntableFitPlace& place = m_fitPlaces[static_cast<std::size_t>(m_framingStep)];
      if (!pose(place.time, place.time, static_cast<int>(std::floor(place.position)))) {
        return;
      }
      addFit(place, m_viewer.framedBodiesBox());
    } else {
      const int frame = m_framingStep - placed;
      const double time = timeOf(frame);
      if (!pose(time, frame == 0 ? time : timeOf(frame - 1), frame)) {
        return;
      }
      const Bnd_Box box = m_viewer.framedBodiesBox();
      m_boxes.push_back(box);
      while (study && m_nextPlace < m_fitPlaces.size() &&
             std::lround(m_fitPlaces[m_nextPlace].position) <= frame) {
        addFit(m_fitPlaces[m_nextPlace], box);
        ++m_nextPlace;
      }
    }
    ++m_framingStep;
    if (m_framingStep >= placed + m_choice.frames && !finishFraming()) {
      return;
    }
    next();
  }

  // The fit of the bodies `box` posed at `place`, seen along the camera
  // turned there (with the turn on, from any side).
  void addFit(const TurntableFitPlace& place, const Bnd_Box& box) {
    const std::optional<TurntableFraming> fit =
        turntableFit(turntableCamera(m_start, m_axis, place.position * m_step), box, m_aspect, m_choice.turn);
    const bool study = m_choice.animate == TurntableAnimate::Study;
    if (!fit) {
      qDebug().noquote() << QStringLiteral("Turntable framing fit at frame %1, %2: no body shown")
                                .arg(QString::number(place.position + 1.0, 'f', 2), timeText(place.time, study));
      return;
    }
    m_fits.push_back({place.position, *fit});
    qDebug().noquote() << QStringLiteral("Turntable framing fit at frame %1, %2: target %3, height %4 mm")
                              .arg(QString::number(place.position + 1.0, 'f', 2), timeText(place.time, study),
                                   vectorText(fit->target.XYZ(), 3), QString::number(fit->height, 'f', 3));
  }

  // Each frame's framing: the fits' target and height interpolated by the
  // frame's place (turntableFramingAt), the height widened where the
  // frame's posed bodies need more around that target, seen through the
  // frame's own camera (turntableHeightNeeded, turntableWidened). The
  // viewport frames and the rendered ones use it alike (cameraOf).
  bool finishFraming() {
    if (m_fits.empty()) {
      fail(QObject::tr("Could not follow the parts: no body is shown."), QStringLiteral("no shown body to frame"));
      return false;
    }
    const std::size_t count = m_boxes.size();
    std::vector<TurntableFraming> interpolated;
    m_fitHeights.clear();
    m_needed.clear();
    for (std::size_t frame = 0; frame < count; ++frame) {
      const TurntableFraming framing = turntableFramingAt(m_fits, static_cast<double>(frame));
      const occ::handle<Graphic3d_Camera> turned =
          turntableCamera(m_start, m_axis, static_cast<double>(frame) * m_step);
      interpolated.push_back(framing);
      m_fitHeights.push_back(framing.height);
      m_needed.push_back(turntableHeightNeeded(turned, m_boxes[frame], framing.target, m_aspect));
    }
    const std::vector<double> heights = turntableWidened(m_fitHeights, m_needed);
    m_framings.clear();
    int enlarged = 0;
    int firstEnlarged = 0;
    int lastEnlarged = 0;
    double most = 0.0;
    for (std::size_t frame = 0; frame < count; ++frame) {
      m_framings.push_back(TurntableFraming{interpolated[frame].target, heights[frame]});
      const double more = heights[frame] - m_fitHeights[frame];
      if (more > 0.0) {
        lastEnlarged = static_cast<int>(frame) + 1;
        firstEnlarged = enlarged == 0 ? lastEnlarged : firstEnlarged;
        ++enlarged;
        most = std::max(most, more);
      }
    }
    m_boxes.clear();
    const TurntableFraming& first = m_framings.front();
    const TurntableFraming& last = m_framings.back();
    qInfo().noquote()
        << QStringLiteral("Turntable framing: follow the parts, %1 fits, target %2 to %3, height %4 to %5 mm, %6")
               .arg(static_cast<int>(m_fits.size()))
               .arg(vectorText(first.target.XYZ(), 3), vectorText(last.target.XYZ(), 3),
                    QString::number(first.height, 'f', 3), QString::number(last.height, 'f', 3),
                    enlarged == 0 ? QStringLiteral("enlarged at no frame")
                                  : QStringLiteral("enlarged at %1 of %2 frames (frames %3 to %4) by up to %5 mm")
                                        .arg(enlarged)
                                        .arg(static_cast<int>(count))
                                        .arg(firstEnlarged)
                                        .arg(lastEnlarged)
                                        .arg(QString::number(most, 'f', 3)));
    if (m_progress) {
      m_progress->setLabelText(QObject::tr("Making the frames…"));
    }
    return true;
  }

  // The frame's pose: the exploded view or the study at the frame's time,
  // a study along its steps from the frame before as its playback goes.
  bool poseFrame() {
    const double time = timeOf(m_frame);
    return pose(time, m_frame == 0 ? time : timeOf(m_frame - 1), m_frame);
  }

  // The frame's camera direction logged with its turn from the frame
  // before, about the axis.
  void logFrame(const gp_Dir& direction) {
    const std::optional<double> step =
        m_previous ? turnAbout(*m_previous, direction, m_axis.Direction()) : std::optional<double>();
    qDebug().noquote() << QStringLiteral("Turntable %1frame %2 of %3: camera direction %4, step %5")
                              .arg(m_preview ? QStringLiteral("preview ") : QString())
                              .arg(m_frame + 1)
                              .arg(m_choice.frames)
                              .arg(vectorText(direction.XYZ(), 4),
                                   step ? QStringLiteral("%1 deg").arg(QString::number(*step, 'f', 2))
                                        : QStringLiteral("-"));
    m_previous = direction;
    if (!m_played) {
      return;
    }
    // The animation's time, and with Follow the parts the frame's target
    // and height used, the fits' height there and how much more the posed
    // bodies took, how much of the frame they fill (their extent over the
    // height, at most 1 / (1 + 2 margin) = 90.9 %), and the change from
    // the frame before.
    QString framed;
    const std::size_t at = static_cast<std::size_t>(m_frame);
    if (at < m_framings.size()) {
      const TurntableFraming& now = m_framings[at];
      const double fill =
          now.height > 0.0 ? m_needed[at] / (1.0 + 2.0 * kTurntableFitMargin) / now.height * 100.0 : 0.0;
      framed = QStringLiteral(", target %1, height %2 mm, fit %3 mm, enlarged by %4 mm, parts %5 % of the frame")
                   .arg(vectorText(now.target.XYZ(), 3), QString::number(now.height, 'f', 3),
                        QString::number(m_fitHeights[at], 'f', 3),
                        QString::number(now.height - m_fitHeights[at], 'f', 3), QString::number(fill, 'f', 1));
      if (at > 0) {
        const TurntableFraming& before = m_framings[at - 1];
        framed += QStringLiteral(", moved %1 mm, height change %2 mm")
                      .arg(QString::number(now.target.Distance(before.target), 'f', 3),
                           QString::number(now.height - before.height, 'f', 3));
      }
    }
    qDebug().noquote() << QStringLiteral("Turntable %1frame %2 of %3: %4 %5 at %6%7")
                              .arg(m_preview ? QStringLiteral("preview ") : QString())
                              .arg(m_frame + 1)
                              .arg(m_choice.frames)
                              .arg(turntableAnimateKey(m_choice.animate), m_choice.content,
                                   timeText(timeOf(m_frame), m_choice.animate == TurntableAnimate::Study), framed);
  }

  void frameWritten() {
    ++m_frame;
    if (m_progress) {
      m_progress->setValue(m_frame);
    }
    next();
  }

  void viewFrame() {
    if (m_done) {
      return;
    }
    gp_Dir direction;
    const QImage image = m_viewer.snapshotFrom(cameraOf(m_frame), m_choice.size, &direction);
    const QString path = framePath(m_frame + 1);
    if (image.isNull() || !image.save(path, "PNG")) {
      fail(QObject::tr("Could not write the frame %1.").arg(QDir::toNativeSeparators(path)),
           QStringLiteral("frame %1 not written: %2").arg(path,
                                                         image.isNull() ? QStringLiteral("the view rendered no picture")
                                                                        : QStringLiteral("the file cannot be written")));
      return;
    }
    logFrame(direction);
    frameWritten();
  }

  // The Preview's frame (mitcad#5433): the frame's camera put on the view,
  // unless anything else moved the view since the frame before (then the
  // camera stays where that took it).
  void previewFrame() {
    if (m_done) {
      return;
    }
    if (m_viewer.turntablePreviewMoved()) {
      m_stopped = QStringLiteral("the camera moved");
      m_keepCamera = true;
      finish();
      return;
    }
    const gp_Dir direction = m_viewer.showTurntablePreviewCamera(cameraOf(m_frame));
    if (m_frame == 0) {
      m_clock.start();
    }
    logFrame(direction);
    frameWritten();
  }

  // The scene and the job's settings for the rendered frames.
  bool prepareRender() {
    m_renderFolder = std::make_unique<QTemporaryDir>();
    if (!m_renderFolder->isValid()) {
      fail(QObject::tr("Could not export the turntable: no temporary folder (%1).").arg(m_renderFolder->errorString()),
           QStringLiteral("no temporary folder: %1").arg(m_renderFolder->errorString()));
      return false;
    }
    m_settings = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("render_settings")}});
    // PNG frames of the turntable's size, opaque (a video has no alpha).
    QJsonObject output = m_settings.value(QStringLiteral("output")).toObject();
    output.insert(QStringLiteral("format"), QStringLiteral("png"));
    output.insert(QStringLiteral("transparent"), false);
    output.insert(QStringLiteral("width"), m_choice.size.width());
    output.insert(QStringLiteral("height"), m_choice.size.height());
    m_settings.insert(QStringLiteral("output"), output);
    const QJsonObject background = m_settings.value(QStringLiteral("background")).toObject();
    if (background.value(QStringLiteral("mode")).toString() == QLatin1String("color")) {
      const QJsonArray rgb = background.value(QStringLiteral("color")).toArray();
      m_top = m_bottom = QColor::fromRgbF(static_cast<float>(rgb.at(0).toDouble()),
                                          static_cast<float>(rgb.at(1).toDouble()),
                                          static_cast<float>(rgb.at(2).toDouble()));
    } else {
      m_viewer.backgroundColors(m_top, m_bottom);
    }
    m_scenePath = m_renderFolder->filePath(QStringLiteral("scene.glb"));
    std::string error;
    // An animation's scene is written at each frame, from the posed bodies.
    if (const occ::handle<Graphic3d_Camera> first = cameraOf(0); !m_played && !writeFrameScene(*first, error)) {
      fail(QObject::tr("Could not export the turntable: the scene cannot be written (%1).").arg(QString::fromStdString(error)),
           QStringLiteral("the scene cannot be written: %1").arg(QString::fromStdString(error)));
      return false;
    }
    const render::WorkerChoice worker = render::RenderClient::workerChoice();
    m_worker = worker.path;
    if (m_worker.isEmpty()) {
      fail(QObject::tr("Could not export the turntable: there is no render worker."), QStringLiteral("no render worker"));
      return false;
    }
    m_render = new render::FinalRender(this);
    // The frame is written at the worker's "done", but the next frame
    // rewrites its job file and scene in the same folder: it starts once
    // this worker has exited, successfully (mitcad#4556; on Windows the
    // ending worker's files cannot be replaced).
    connect(m_render, &render::FinalRender::finished, this, [this](const QString&, const QSize&, int, double) {
      if (m_done) {
        return;
      }
      m_sinceImage.start();
      logFrame(m_renderDirection);
    });
    connect(m_render, &render::FinalRender::exited, this, [this](const QString& problem) {
      if (m_done) {
        return;
      }
      if (!problem.isEmpty()) {
        fail(QObject::tr("Could not render the frame %1: %2.").arg(m_frame + 1).arg(problem),
             QStringLiteral("frame %1 not rendered: %2").arg(m_frame + 1).arg(problem));
        return;
      }
      qDebug().noquote() << QStringLiteral("Turntable frame %1 of %2: render worker exited %3 ms after its image")
                                .arg(m_frame + 1)
                                .arg(m_choice.frames)
                                .arg(m_sinceImage.isValid() ? m_sinceImage.elapsed() : 0);
      frameWritten();
    });
    connect(m_render, &render::FinalRender::failed, this, [this](const QString& reason) {
      fail(QObject::tr("Could not render the frame %1: %2.").arg(m_frame + 1).arg(reason),
           QStringLiteral("frame %1 not rendered: %2").arg(m_frame + 1).arg(reason));
    });
    if (m_played) {
      qInfo().noquote() << QStringLiteral("Turntable render scene: written at each frame, worker %1").arg(m_worker);
    } else {
      qInfo().noquote() << QStringLiteral("Turntable render scene: %1 bodies, worker %2").arg(m_sceneBodies).arg(m_worker);
    }
    return true;
  }

  // The render camera of a frame's camera.
  render::Camera renderCameraOf(const Graphic3d_Camera& turned) const {
    render::Camera camera;
    const auto xyz = [](const gp_XYZ& v) { return std::array<double, 3>{v.X(), v.Y(), v.Z()}; };
    camera.eye = xyz(turned.Eye().XYZ());
    camera.target = xyz(turned.Center().XYZ());
    camera.up = xyz(turned.Up().XYZ());
    camera.perspective = !turned.IsOrthographic();
    // Framed to follow the parts the camera has the frame's aspect already.
    camera.halfHeight = turned.ViewDimensions().Y() / 2.0;
    // The frame's aspect: its height shows the view's height, as the view
    // style's frames do.
    camera.aspect = static_cast<double>(m_choice.size.width()) / m_choice.size.height();
    // About the group of bodies it looks at, without others absurdly far
    // away (mitcad#7853), by the frame's own direction, exact also halfway to
    // them.
    if (const std::optional<RenderedGroup> group = renderedGroup(turned, m_sceneGroups, m_choice.size.height())) {
      render::frameGroup(camera, *group);
    }
    return camera;
  }

  // The scene file for a frame seen through `turned`: of the shown bodies as
  // they are posed (their meshes the ones the view has), about the group the
  // frame shows (render::originOf). An animation's is written for each frame,
  // else one does for all unless the turn comes to look at another group.
  bool writeFrameScene(const Graphic3d_Camera& turned, std::string& error) {
    if (!m_played && m_sceneOrigin && render::originOf(renderCameraOf(turned), m_sceneBox) == *m_sceneOrigin) {
      return true;
    }
    const render::ShownScene shown = render::readShownScene(m_viewer, m_renderFolder->path());
    m_sceneGroups = shown.groups;
    m_sceneBox = shown.box;
    m_sceneBodies = shown.bodies;
    const render::Origin origin = render::originOf(renderCameraOf(turned), m_sceneBox);
    if (!render::writeShownScene(shown, origin, m_scenePath, error)) {
      return false;
    }
    m_sceneOrigin = origin;
    return true;
  }

  void renderFrame() {
    if (m_done) {
      return;
    }
    const occ::handle<Graphic3d_Camera> turned = cameraOf(m_frame);
    std::string error;
    if (!writeFrameScene(*turned, error)) {
      fail(QObject::tr("Could not render the frame %1: the scene cannot be written (%2).")
               .arg(m_frame + 1)
               .arg(QString::fromStdString(error)),
           QStringLiteral("frame %1 scene not written: %2").arg(m_frame + 1).arg(QString::fromStdString(error)));
      return;
    }
    if (m_played) {
      qDebug().noquote() << QStringLiteral("Turntable render scene of frame %1: %2 bodies")
                                .arg(m_frame + 1)
                                .arg(m_sceneBodies);
    }
    m_renderDirection = turned->Direction();
    QJsonObject job = render::finalJob(m_settings, m_host.documentFolder(), m_scenePath,
                                       render::finalView(renderCameraOf(*turned), m_choice.size),
                                       framePath(m_frame + 1), m_top, m_bottom, QString(), *m_sceneOrigin);
    job.insert(QStringLiteral("device"), render::renderDeviceChoice());
    if (!m_render->start(m_worker, job, m_renderFolder->filePath(QStringLiteral("job.json")))) {
      return; // failed() follows
    }
    qDebug().noquote() << QStringLiteral("Turntable frame %1 of %2: render job written, worker started")
                              .arg(m_frame + 1)
                              .arg(m_choice.frames);
    if (m_progress) {
      m_progress->setLabelText(QObject::tr("Rendering frame %1 of %2…").arg(m_frame + 1).arg(m_choice.frames));
    }
  }

  void framesDone() {
    if (!m_choice.framesFolder.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Turntable frames saved %1: %2 frames, %3 x %4")
                               .arg(m_folder)
                               .arg(m_choice.frames)
                               .arg(m_choice.size.width())
                               .arg(m_choice.size.height());
    }
    if (!turntableHasVideo(m_choice.output)) {
      m_host.showStatus(QObject::tr("Turntable frames saved in %1.").arg(QDir::toNativeSeparators(m_folder)),
                        NoticeLevel::Information);
      qInfo().noquote() << QStringLiteral("Turntable done: %1 frames").arg(m_choice.frames);
      finish();
      return;
    }
    encode();
  }

  // The video from the frames by the FFmpeg program.
  void encode() {
    QProcess listing;
    listing.start(m_choice.ffmpeg, {QStringLiteral("-hide_banner"), QStringLiteral("-encoders")});
    listing.waitForFinished(10000);
    m_encoder = turntableEncoder(m_choice.output, QString::fromUtf8(listing.readAllStandardOutput()));
    if (m_encoder.isEmpty()) {
      fail(QObject::tr("Could not encode the video: the FFmpeg program has no encoder for %1.")
               .arg(turntableExtension(m_choice.output).toUpper()),
           QStringLiteral("no %1 encoder in %2").arg(turntableExtension(m_choice.output), m_choice.ffmpeg));
      return;
    }
    if (m_progress) {
      m_progress->setLabelText(QObject::tr("Encoding the video…"));
    }
    m_ffmpeg = new QProcess(this);
    m_ffmpeg->setWorkingDirectory(m_folder);
    m_ffmpeg->setProcessChannelMode(QProcess::MergedChannels);
    const QStringList arguments = turntableFfmpegArguments(m_choice.output, m_encoder, m_choice.fps, m_choice.size,
                                                           m_choice.frames, m_choice.video, m_choice.quality);
    connect(m_ffmpeg, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
      const QString said = QString::fromUtf8(m_ffmpeg->readAll()).trimmed();
      if (m_done) {
        return;
      }
      if (status != QProcess::NormalExit || code != 0) {
        const QString last = said.section(QLatin1Char('\n'), -1).trimmed();
        fail(QObject::tr("Could not encode the video: %1.").arg(last.isEmpty() ? QObject::tr("FFmpeg ended with code %1").arg(code) : last),
             QStringLiteral("FFmpeg ended with code %1: %2").arg(code).arg(said));
        return;
      }
      encoded();
    });
    connect(m_ffmpeg, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
      if (error == QProcess::FailedToStart && !m_done) {
        fail(QObject::tr("Could not start the FFmpeg program %1.").arg(QDir::toNativeSeparators(m_choice.ffmpeg)),
             QStringLiteral("FFmpeg did not start: %1").arg(m_choice.ffmpeg));
      }
    });
    qInfo().noquote() << QStringLiteral("Turntable encoding: %1 %2").arg(m_choice.ffmpeg, arguments.join(QLatin1Char(' ')));
    m_ffmpeg->start(m_choice.ffmpeg, arguments);
  }

  // The written video checked by its container: its frames and size.
  void encoded() {
    const TurntableVideo video = readTurntableVideo(m_choice.video);
    const QString shown = QDir::toNativeSeparators(m_choice.video);
    if (!video.ok) {
      fail(QObject::tr("Could not read the video %1 back: %2.").arg(shown, video.error),
           QStringLiteral("video %1 not read back: %2").arg(m_choice.video, video.error));
      return;
    }
    qInfo().noquote() << QStringLiteral("Turntable video saved %1: %2 frames, %3 x %4 (%5, %6 fps)")
                             .arg(m_choice.video)
                             .arg(video.frames)
                             .arg(video.width)
                             .arg(video.height)
                             .arg(m_encoder)
                             .arg(m_choice.fps);
    if (video.frames != m_choice.frames || video.width != m_choice.size.width() ||
        video.height != m_choice.size.height()) {
      m_host.showStatus(QObject::tr("The video %1 has %2 frames of %3 × %4 pixels, not %5 of %6 × %7.")
                            .arg(shown)
                            .arg(video.frames)
                            .arg(video.width)
                            .arg(video.height)
                            .arg(m_choice.frames)
                            .arg(m_choice.size.width())
                            .arg(m_choice.size.height()),
                        NoticeLevel::Warning);
      qWarning().noquote() << QStringLiteral("Turntable video differs: %1 frames of %2 x %3 written, %4 of %5 x %6 asked")
                                  .arg(video.frames)
                                  .arg(video.width)
                                  .arg(video.height)
                                  .arg(m_choice.frames)
                                  .arg(m_choice.size.width())
                                  .arg(m_choice.size.height());
    } else {
      m_host.showStatus(QObject::tr("Turntable saved as %1.").arg(shown), NoticeLevel::Information);
    }
    qInfo().noquote() << QStringLiteral("Turntable done: %1 frames, video %2").arg(m_choice.frames).arg(m_choice.video);
    finish();
  }

  void cancel() {
    if (m_done) {
      return;
    }
    if (m_ffmpeg != nullptr && m_ffmpeg->state() != QProcess::NotRunning) {
      m_ffmpeg->kill();
    }
    // Also a worker that has written its frame and is still ending
    // (mitcad#4556).
    if (m_render != nullptr && m_render->hasProcess()) {
      m_render->cancel();
    }
    qInfo().noquote() << QStringLiteral("Turntable cancelled after %1 of %2 frames").arg(m_frame).arg(m_choice.frames);
    m_host.showStatus(QObject::tr("Export Turntable canceled."), NoticeLevel::Information);
    finish();
  }

  void fail(const QString& text, const QString& log) {
    if (m_done) {
      return;
    }
    qWarning().noquote() << (m_preview ? QStringLiteral("Turntable preview failed: %1")
                                       : QStringLiteral("Turntable failed: %1"))
                                .arg(logname::text(log));
    m_host.showStatus(text, NoticeLevel::Error);
    m_problem = text;
    finish();
  }

  void finish() {
    m_done = true;
    if (m_liveView) {
      m_liveView->rest(this, false);
    }
    if (m_played && m_posed) {
      // The design as it was: its own placements, the exploded view shown
      // as before; once the model is idle (a render's end may come at any
      // time), after this job is gone.
      DocumentHost* host = &m_host;
      std::function<void()> restore = m_content.restore;
      const QString after = m_preview ? QStringLiteral("after the preview") : QStringLiteral("after the export");
      m_host.whenIdle(m_window, [host, restore, after] {
        restore();
        logAnimationRevision(*host, after);
      });
    }
    if (m_preview) {
      endPreview();
    }
    if (m_progress) {
      m_progress->hide();
      m_progress->deleteLater();
    }
    deleteLater();
  }

  // The Preview's end: the view's camera back at its start (unless another
  // move took the view), logged with whether it is, and the dialog told.
  void endPreview() {
    if (m_viewing) {
      m_viewer.endTurntablePreview(m_keepCamera ? occ::handle<Graphic3d_Camera>() : m_start);
      m_viewing = false;
    }
    const bool back = !turntableCameraMoved(*m_start, *m_viewer.viewCamera());
    const QString how = m_problem.isEmpty() ? (m_stopped.isEmpty() ? QStringLiteral("played") : m_stopped)
                                            : QStringLiteral("failed");
    qInfo().noquote() << QStringLiteral("Turntable preview ended (%1): %2 of %3 frames in %4 s, the camera %5")
                             .arg(how)
                             .arg(m_frame)
                             .arg(m_choice.frames)
                             .arg(QString::number(m_clock.isValid() ? m_clock.elapsed() / 1000.0 : 0.0, 'f', 2),
                                  back ? QStringLiteral("back at its start")
                                       : QStringLiteral("left where another move took it"));
    if (m_ended) {
      const TurntablePreviewEnded ended = std::move(m_ended);
      m_ended = nullptr;
      ended(m_problem);
    }
  }

  OcctViewer& m_viewer;
  DocumentHost& m_host;
  QWidget* m_window;
  TurntableChoice m_choice;
  gp_Ax1 m_axis;
  occ::handle<Graphic3d_Camera> m_start;
  double m_step = 0.0;
  QString m_folder;
  std::unique_ptr<QTemporaryDir> m_temporary;
  QPointer<QProgressDialog> m_progress;
  int m_frame = 0; // frames written
  std::optional<gp_Dir> m_previous;
  bool m_done = false;
  // Rendered frames.
  std::unique_ptr<QTemporaryDir> m_renderFolder;
  QJsonObject m_settings;
  QString m_scenePath;
  // The scene file's bodies: how many, their groups absurdly far apart
  // (render::ShownScene::groups), their box, and the place it is written
  // about; none before the first (writeFrameScene).
  std::size_t m_sceneBodies = 0;
  std::vector<Bnd_Box> m_sceneGroups;
  Bnd_Box m_sceneBox;
  std::optional<render::Origin> m_sceneOrigin;
  QString m_worker;
  QColor m_top;
  QColor m_bottom;
  render::FinalRender* m_render = nullptr;
  gp_Dir m_renderDirection;
  QElapsedTimer m_sinceImage; // from the worker's "done" to its exit
  // The video.
  QProcess* m_ffmpeg = nullptr;
  QString m_encoder;
  // An exploded view or a motion study played (mitcad#3840).
  TurntableContentHost m_content;
  bool m_played = false;
  bool m_posed = false; // the bodies were posed: shown as they were at the end
  double m_aspect = 1.0;
  // Follow the parts (mitcad#4581): the places fitted, the fits, the
  // frames' bodies boxes while they are worked out, and then each frame's
  // framing, the fits' height there and the height its bodies need.
  std::vector<TurntableFitPlace> m_fitPlaces;
  std::vector<TurntableFitSample> m_fits;
  std::vector<Bnd_Box> m_boxes;
  int m_framingStep = 0;
  std::size_t m_nextPlace = 0;
  std::vector<TurntableFraming> m_framings;
  std::vector<double> m_fitHeights;
  std::vector<double> m_needed;
  // The Preview (mitcad#5433): its end's call to the dialog, whether the
  // view shows its cameras, the clock from its first frame, why it stopped
  // early or failed, and whether another move took the camera.
  bool m_preview = false;
  TurntablePreviewEnded m_ended;
  bool m_viewing = false;
  QElapsedTimer m_clock;
  QString m_stopped;
  QString m_problem;
  bool m_keepCamera = false;
  QPointer<RenderMode> m_liveView; // rests while the frames render (mitcad#5741)
};

// The selection's first item that can have an axis: a round face, a
// circle or an arc, a construction or origin axis.
std::optional<SelectionItem> axisItemOf(const Selection& selection) {
  for (const SelectionItem& item : selection) {
    const bool round = item.geometry == QLatin1String("cylinder") || item.geometry == QLatin1String("cone") ||
                       item.geometry == QLatin1String("torus") || item.geometry == QLatin1String("circle") ||
                       item.geometry == QLatin1String("arc");
    if (item.kind == SelectKind::Axis || ((item.kind == SelectKind::Face || item.kind == SelectKind::Edge) && round)) {
      return item;
    }
  }
  return std::nullopt;
}

// The turntable's axis `key` through the middle of the shown bodies' box
// (OcctViewer::framedBodiesBox; else the start camera's target): the
// design's Z, Y or X, the view's up, or the selected item's axis as the
// measure query gives it; nullopt when
// the selection has none. The export and its Preview alike.
std::optional<gp_Ax1> turntableAxisOf(OcctViewer& viewer, DocumentHost& host, const QString& key,
                                      const Graphic3d_Camera& start, const std::optional<SelectionItem>& axisItem) {
  gp_Pnt centre = start.Center();
  const Bnd_Box box = viewer.framedBodiesBox();
  if (!box.IsVoid()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    centre = gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
  }
  if (key == QLatin1String("y")) {
    return gp_Ax1(centre, gp::DY());
  }
  if (key == QLatin1String("x")) {
    return gp_Ax1(centre, gp::DX());
  }
  if (key == QLatin1String("up")) {
    return gp_Ax1(centre, start.Up());
  }
  if (key != QLatin1String("selection")) {
    return gp_Ax1(centre, gp::DZ());
  }
  // The item's axis as the measure query gives it (reference/construction-measure.md,
  // "Measure with axes"), in the design's coordinates.
  QJsonObject answer;
  if (axisItem) {
    QJsonObject reference = axisItem->reference().toObject();
    if (!axisItem->occurrence.isEmpty()) {
      reference.insert(QStringLiteral("occurrence"), axisItem->occurrence);
    }
    try {
      answer = host.model()
                   .queryObject({{QStringLiteral("query"), QStringLiteral("measure")}, {QStringLiteral("a"), reference}})
                   .value(QStringLiteral("a"))
                   .toObject()
                   .value(QStringLiteral("axis"))
                   .toObject();
    } catch (const std::exception& error) {
      qWarning().noquote() << QStringLiteral("Turntable axis not measured: %1")
                                  .arg(logname::text(QString::fromUtf8(error.what())));
    }
  }
  const QJsonArray origin = answer.value(QStringLiteral("origin")).toArray();
  const QJsonArray direction = answer.value(QStringLiteral("direction")).toArray();
  const gp_XYZ along(direction.at(0).toDouble(), direction.at(1).toDouble(), direction.at(2).toDouble());
  if (origin.size() != 3 || direction.size() != 3 || along.Modulus() < 1e-12) {
    return std::nullopt;
  }
  return gp_Ax1(gp_Pnt(origin.at(0).toDouble(), origin.at(1).toDouble(), origin.at(2).toDouble()), gp_Dir(along));
}

} // namespace

void ViewController::exportTurntable() {
  const std::optional<SelectionItem> axisItem = currentSelection ? axisItemOf(currentSelection()) : std::nullopt;
  TurntableDialogInput input;
  const QString name = m_documentName.isEmpty() ? tr("Turntable") : m_documentName;
  const QString folder = m_host.exportStartFolder(m_host.documentFolder());
  input.start = folder.isEmpty() ? name + QStringLiteral(".mp4") : QDir(folder).filePath(name + QStringLiteral(".mp4"));
  input.view = m_viewer.size();
  input.renderer = m_render != nullptr;
  if (axisItem) {
    input.selectedAxis = SelectionItem::kindText(axisItem->kind);
  }
  // The exploded views and motion studies the frames can play (mitcad#3840).
  if (turntableContent.explodeViews) {
    input.explodeViews = turntableContent.explodeViews();
  }
  if (turntableContent.studies) {
    input.studies = turntableContent.studies();
  }
  if (turntableContent.shownExplode) {
    input.shownExplode = turntableContent.shownExplode();
  }
  // Preview (mitcad#5433): the export's own job, its frames put on the view
  // at the frame rate, started once the model is idle as the export is.
  input.preview = [this, axisItem](const TurntableChoice& choice, TurntablePreviewEnded ended) -> TurntablePreviewStop {
    auto job = std::make_shared<QPointer<TurntableJob>>();
    auto stopped = std::make_shared<bool>(false);
    m_host.whenIdle(this, [this, choice, axisItem, ended, job, stopped] {
      if (*stopped) {
        ended(QString());
        return;
      }
      m_viewer.settleCamera();
      const occ::handle<Graphic3d_Camera> start = new Graphic3d_Camera(m_viewer.viewCamera());
      const std::optional<gp_Ax1> axis = turntableAxisOf(m_viewer, m_host, choice.axis, *start, axisItem);
      if (!axis) {
        qWarning().noquote() << "Turntable preview failed: the selection has no axis";
        ended(tr("The selection has no axis to turn about."));
        return;
      }
      *job = new TurntableJob(m_viewer, m_host, m_window, choice, *axis, start, turntableContent, ended);
      (*job)->run();
    });
    return [job, stopped](const QString& why) {
      *stopped = true;
      if (*job) {
        (*job)->stopPreview(why);
      }
    };
  };
  const std::optional<TurntableChoice> choice = askTurntable(m_window, input);
  if (!choice) {
    return;
  }
  // The folder the frames' folder or the video is in, so that the next
  // export proposes its own beside it, not inside it (mitcad#4886).
  rememberDialogFolder(DialogGroup::Export,
                       choice->video.isEmpty() ? QDir::cleanPath(choice->framesFolder) : choice->video);
  TurntableChoice chosen = *choice;
  // The view's visual style while the view shows the rendered picture (the
  // Rendered style or the Render workspace, mitcad#4886): that picture is
  // of the view's camera only, so the frames are rendered as Rendered
  // renders them, one render a frame through the turned camera.
  if (!chosen.rendered && ((m_render != nullptr && m_render->isEnabled()) || m_viewer.showsRenderedImage())) {
    chosen.rendered = true;
    qInfo().noquote() << QStringLiteral("Turntable style: the view is rendered: the frames rendered by the render worker");
  }
  // The view's shapes and the model are read only while no job runs.
  m_host.whenIdle(this, [this, chosen, axisItem] {
    // From where the view is going: a camera animation ended, a pending
    // fit made.
    m_viewer.settleCamera();
    const occ::handle<Graphic3d_Camera> start = new Graphic3d_Camera(m_viewer.viewCamera());
    // Through the middle of the shown bodies, else the view's target.
    const std::optional<gp_Ax1> axis = turntableAxisOf(m_viewer, m_host, chosen.axis, *start, axisItem);
    if (!axis) {
      m_host.showStatus(tr("Could not export the turntable: the selection has no axis."), NoticeLevel::Error);
      qWarning().noquote() << "Turntable failed: the selection has no axis";
      return;
    }
    auto* job = new TurntableJob(m_viewer, m_host, m_window, chosen, *axis, start, turntableContent);
    job->setLiveView(m_render);
    job->run();
  });
}

} // namespace mitcad
