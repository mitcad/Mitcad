// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

#include <QColor>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QPointer>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QWidget>

#include "framework/EventFilterGuard.hpp"
#include "render/RenderBatch.hpp"
#include "render/LastRender.hpp"
#include "render/ShownScene.hpp"

class QBoxLayout;
class QCheckBox;
class QComboBox;
class QDialogButtonBox;
class QDoubleSpinBox;
class QGroupBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QProgressBar;
class QPushButton;
class QSpinBox;

namespace mitcad {

class DocumentHost;
class OcctViewer;

namespace render {
class FinalRender;
}

class RenderFrameOverlay;
class RenderViewPreview;

// The final render to an image file (mitcad#48, docs/rendering.md "Final
// render") as a panel: the render settings' `output` section (size,
// aspect, samples, time limit, denoising, transparency, format; each
// change a model command and an undo step), the camera (the current view,
// a named view or a shot of the Render workspace, mitcad#2013), and the
// render itself: the shown bodies with the document's environment and
// look, rendered by the render worker in its batch mode (mitcad-render
// --batch), with progress, Render, Cancel and Save…. With a fixed aspect
// the view shows the image's frame while the panel shows.
//
// Render Image (RenderImageDialog) shows the image as it refines in a
// preview of its own; the Render workspace's Output stage (setInView) shows
// it in the view itself, in the image's frame, and adds Render All Shots'
// folder, its "running · waiting" count and its results (renderAllShots,
// renderRows, run by the workspace's Output group: each checked shot or
// standard view rendered one after the other, through its own camera off
// the view, and saved into the output folder; also with the workspace left,
// mitcad#5432).
//
// Both panels of a design window share its newest finished render
// (render::LastRender, mitcad#4089): Save… in either writes the newest
// render of the design, and a panel shows it once it is there; while a
// panel renders, or after its render was cancelled or failed, it offers no
// older image.
//
// Places are logged as "Render image <part> at x,y" in the main window's
// coordinates.
class RenderImagePanel : public QWidget {
  Q_OBJECT

public:
  RenderImagePanel(DocumentHost& host, OcctViewer& viewer, QWidget* parent = nullptr);
  ~RenderImagePanel() override;

  // The settings as the model has them now (after any change of the
  // document: undo, redo, opening), the named views and the shots too.
  void refresh();
  // The design's folder (relative environment images, where Save starts,
  // the output folder's default) and its name (the image's default name).
  void setDocument(const QString& folder, const QString& name);
  bool isRendering() const;
  // The image in the view instead of a preview of its own, with the
  // output folder and Render All Shots (the Render workspace).
  void setInView(bool inView);
  // The render's camera: a shot's id (mitcad#2013); empty: the current
  // view. Logged as "Render image camera <shot name>".
  void setShot(const QString& id);
  // The folder Render All Shots saves into: the user's choice, else the
  // design's folder (empty for an unsaved design).
  QString outputFolder() const;
  // The image in the view (setInView) taken away: the live view shows again.
  void clearViewImage();
  // Asked before Render All Shots starts (the workspace's Ready to
  // Render); false stops it.
  std::function<bool()> beforeRenderAll;
  // A row of Render All Shots (mitcad#5432): a shot (`id` its id) or a
  // standard view (`standard`, `id` one of standardViews' keys) fitted to
  // the shown bodies; "home" is the design's Home view, else the default
  // view fitted.
  struct BatchRow {
    bool standard = false;
    QString id;
  };
  // The standard views Render All Shots offers, in the list's order: the
  // key ("front", …, "home") and the shown name ("Front", …, "Home"), which
  // is the image's name too.
  static QList<QPair<QString, QString>> standardViews();
  // Render All Shots is running: between its renders too.
  bool isBatchRunning() const { return m_batchRunning; }
  // The Render workspace shown (true) or left (mitcad#5432): while it is
  // left a running Render All Shots goes on, its images not over the view,
  // and the status line says "Render All Shots: N of M done" after each.
  void setWorkspaceShown(bool shown);
  // Render, Cancel and Save…, for a window that adds its own buttons.
  QDialogButtonBox* buttons() const { return m_buttons; }
  QPushButton* renderButton() const { return m_render; }

public slots:
  void startRender();
  void cancelRender();
  void save();
  // Every shot rendered one after the other (mitcad#2013) and saved into
  // the output folder as "<design>-<shot>.<extension>".
  void renderAllShots();
  // The rows in their order (the Output stage's checked rows, mitcad#5432),
  // each saved as "<design>-<shot or view>.<extension>"; with `sheet` and
  // exactly four rows also "<design>-4 views.<extension>", the four images
  // two by two in that order. Each row is rendered by the render worker
  // through its own camera, taken when it starts, off the view; the scene
  // is written once at the start, so that navigating, leaving the Render
  // workspace or editing the design changes none of its images.
  void renderRows(const QList<BatchRow>& rows, bool sheet);
  void setOutputFolder(const QString& folder);

signals:
  // A render started (true) or ended: finished, failed or cancelled.
  void renderingChanged(bool rendering);
  // The image shows in the view (setInView), or no longer does.
  void viewImageShown(bool shown);
  // Render All Shots started (true) or ended (mitcad#5432).
  void batchChanged(bool running);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  QJsonValue value(const QString& field) const; // of the output section
  void change(const QString& field, const QJsonValue& value);
  void choosePreset(int index);
  void renderScene(); // once the model is idle
  void showProgress(int samples, int total, double seconds, double remaining);
  void showPreview(const QString& path);
  void setRendering(bool rendering);
  void updateEnabled();
  void updateFrame();
  double viewAspect() const;
  void logLayout();
  // Writes the finished render `image` to `path`, with the shown
  // annotations over it when asked; false with `error` set when it cannot.
  bool writeImage(const render::FinishedImage& image, const QString& path, QString& error);
  // The render Save… writes: the design's newest one once this panel shows
  // it; null while it shows none (rendering, cancelled, failed).
  const render::FinishedImage* offered() const;
  // The design's newest render shown, unless this panel renders.
  void showFinished();
  void updateSave();
  // The render of `camera` at `size` with `settings` of the scene at
  // `scenePath`, written about `origin`, into this render's folder m_dir
  // (made by the caller); false
  // (with the message shown) when the worker cannot start.
  void startJob(const render::Camera& camera, const QSize& size, const QJsonObject& settings,
                const QString& scenePath, const render::Origin& origin, const QString& cameraName, std::size_t bodies);
  // The background behind the bodies of `settings`: its colour, or the
  // view's.
  void backgroundOf(const QJsonObject& settings, QColor& top, QColor& bottom) const;
  // Render All Shots: the scene written once the model is idle, then the
  // rows; the next row of the queue, or the end.
  void startBatch();
  void renderNextShot();
  void finishShot(const QString& outcome);
  void finishBatch();
  // The 2×2 image of the four images written (mitcad#5432).
  void writeSheet();
  void showBatch();
  // While the Render workspace is left: its count in the status line.
  void showBatchStatus();
  QString shotName(const QString& id) const;
  // A shot's Display State (mitcad#5547): its name, empty for none; and
  // whether the design has a state of that name (a deleted one leaves the
  // shot its name, and the render shows what the design shows).
  QString shotDisplayState(const QString& id) const;
  bool hasDisplayState(const QString& name) const;
  // The scene of the bodies a render shows, its images into `folder`: those the
  // Display State `state` shows when the design has it, else those the view
  // shows (render/ShownScene.hpp). `gone`: `state` was named but the design
  // no longer has it. Logged as "Render image scene: …".
  bool readScene(const QString& state, const QString& folder, render::ShownScene& read, std::string& error,
                 bool& gone) const;

  DocumentHost& m_host;
  OcctViewer& m_viewer;
  EventFilterGuard m_viewerFilter{this}; // its resizes; the view may go first (mitcad#226)
  QJsonObject m_settings;
  QString m_documentFolder;
  QString m_documentName;
  bool m_inView = false;
  QBoxLayout* m_columns = nullptr;
  QComboBox* m_camera = nullptr;
  QComboBox* m_preset = nullptr;
  QSpinBox* m_width = nullptr;
  QSpinBox* m_height = nullptr;
  QComboBox* m_aspect = nullptr;
  QSpinBox* m_samples = nullptr;
  QDoubleSpinBox* m_timeLimit = nullptr;
  QCheckBox* m_denoise = nullptr;
  QCheckBox* m_transparent = nullptr;
  QCheckBox* m_measurements = nullptr; // the shown measurements over the saved image (mitcad#649)
  QJsonObject m_finalView;             // the running render's camera (render::finalView)
  QComboBox* m_format = nullptr;
  QSpinBox* m_quality = nullptr;
  QLabel* m_preview = nullptr;
  QProgressBar* m_progress = nullptr;
  QLabel* m_status = nullptr;
  QLabel* m_message = nullptr;
  QDialogButtonBox* m_buttons = nullptr;
  QPushButton* m_render = nullptr;
  QPushButton* m_cancel = nullptr;
  QPushButton* m_save = nullptr;
  // Render All Shots (mitcad#2013).
  QGroupBox* m_batchBox = nullptr;
  QLineEdit* m_folder = nullptr;
  QPushButton* m_browseFolder = nullptr;
  QLabel* m_batchCount = nullptr;
  QListWidget* m_results = nullptr;
  // The scene file of some of its rows, in m_batchScene: one for each Display
  // State their shots name, made once for rows of the same bodies whose
  // cameras look at the same group of them (render::originOf, mitcad#7853).
  struct BatchScene {
    QString path;
    render::Origin origin{};
    std::size_t bodies = 0;
    bool gone = false; // its Display State was deleted: the shown bodies'
  };
  // A row of Render All Shots with its camera, taken when the batch starts.
  struct BatchItem {
    QString id;   // the shot's id or the standard view's key, for the log
    QString name; // the shot's or the view's name: the list's and the file's
    render::Camera camera;
    // A shot's Display State (mitcad#5547): its own scene of the state's
    // bodies; empty, the shown bodies' scene.
    QString displayState;
    BatchScene scene; // from startBatch on
  };
  QList<BatchItem> m_queue; // the rows still waiting
  BatchItem m_batchItem;    // the row rendering now
  bool m_batchActive = false; // a row renders (m_batchItem)
  bool m_batchRunning = false; // Render All Shots runs, between its rows too
  bool m_batchSheet = false;   // the 2×2 image at the end
  QJsonObject m_batchSettings; // the render settings at its start
  QSize m_batchSize;
  QString m_batchFolder;
  std::shared_ptr<QTemporaryDir> m_batchScene; // the scenes, each written once
  QStringList m_batchWritten; // the images saved, in the rows' order
  bool m_workspaceShown = true;
  bool m_renderCurrentView = false; // the running render's camera is the view's own
  int m_batchTotal = 0;
  int m_batchDone = 0;
  QPointer<RenderFrameOverlay> m_frame;
  QPointer<RenderViewPreview> m_viewImage;
  render::FinalRender* m_job = nullptr;
  QJsonObject m_jobSpec;      // the last render's job, for the shipped worker after a picked one (mitcad#1332)
  QString m_worker;           // the worker it started
  bool m_workerPicked = false; // the one picked in Preferences
  // The scene, the job, previews and the image of this panel's render;
  // shared with render::LastRender, which keeps it while it is the newest.
  std::shared_ptr<QTemporaryDir> m_dir;
  QPointer<render::LastRender> m_last; // the design window's newest render (mitcad#4089)
  std::uint64_t m_shown = 0;           // the number of the render shown and offered; 0: none
  QString m_imageFormat; // the running render's output.format
  bool m_waiting = false; // for the model to be idle
  bool m_building = false;
  bool m_refreshWaits = false; // refresh() waits until no job holds the model
  QString m_logged;
};

} // namespace mitcad
