// SPDX-License-Identifier: MIT
#include "render/RenderImagePanel.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <iterator>
#include <utility>
#include <vector>

#include <QCheckBox>
#include <QComboBox>
#include <QDateTime>
#include <QRect>
#include <QDialogButtonBox>
#include <QListWidget>
#include <QLineEdit>
#include <QDir>
#include <QDoubleSpinBox>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QImage>
#include <QJsonArray>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QPixmap>
#include <QProgressBar>
#include <QPushButton>
#include <QShowEvent>
#include <QSpinBox>
#include <QVBoxLayout>
#include <QtLogging>

#include <Graphic3d_Camera.hxx>

#include "OcctViewer.hpp"
#include "browser/DocumentHost.hpp"
#include "framework/AtomicCopy.hpp"
#include "framework/DialogFolders.hpp"
#include "framework/Icons.hpp"
#include "framework/NumberedFileName.hpp"
#include "framework/PlaceWatcher.hpp"
#include "framework/TestSync.hpp"
#include "framework/Theme.hpp"
#include "mcp/LogNames.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderClient.hpp"
#include "render/RenderDecals.hpp"
#include "render/RenderDevice.hpp"
#include "render/RenderScene.hpp"
#include "render/RenderWorkerChoice.hpp"
#include "render/ShownScene.hpp"
#include "view/DefaultView.hpp"
#include "view/FarGroups.hpp"
#include "view/MeasurementDrawing.hpp"

#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"

#include "../platform/MacDialogs.hpp"

namespace mitcad {

namespace {

// The size presets: width, height (a fixed aspect).
struct SizePreset {
  int width;
  int height;
  const char* name;
};
const SizePreset kPresets[] = {
    {640, 480, nullptr},
    {800, 600, nullptr},
    {1280, 720, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "HD")},
    {1920, 1080, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "Full HD")},
    {2560, 1440, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "QHD")},
    {3840, 2160, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "4K UHD")},
    {1080, 1080, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "square")},
    {1080, 1350, QT_TRANSLATE_NOOP("mitcad::RenderImagePanel", "portrait")},
};

constexpr QSize kPreviewSize(400, 300);

QString number(double value) { return QString::number(value, 'g', 6); }

// Seconds below a minute, else minutes and seconds.
QString duration(double seconds) {
  if (seconds < 59.5) {
    return QObject::tr("%1 s").arg(std::max(0.0, seconds), 0, 'f', seconds < 10.0 ? 1 : 0);
  }
  const int whole = static_cast<int>(std::lround(seconds));
  return QStringLiteral("%1:%2").arg(whole / 60).arg(whole % 60, 2, 10, QLatin1Char('0'));
}

std::array<double, 3> xyz(const gp_XYZ& v) { return {v.X(), v.Y(), v.Z()}; }

// A point or a direction of a render's camera as "x y z", to a thousandth
// (the log line "Render image view: ...", mitcad#5507).
QString pointText(const std::array<double, 3>& v) {
  return QStringLiteral("%1 %2 %3").arg(v[0], 0, 'f', 3).arg(v[1], 0, 'f', 3).arg(v[2], 0, 'f', 3);
}

// The camera drop-down's entries: what (UserRole: a view's name or a
// shot's id) and of which kind (kKindRole: "view", "shot"; none for the
// current view).
constexpr int kKindRole = Qt::UserRole + 1;

// The name a file of a shot gets: its name without the characters file
// systems refuse.
QString fileNamePart(QString name) {
  static const QString refused = QStringLiteral("\\/:*?\"<>|");
  for (QChar& c : name) {
    if (refused.contains(c) || c.unicode() < 32) {
      c = QLatin1Char('_');
    }
  }
  return name.trimmed().isEmpty() ? QStringLiteral("shot") : name.trimmed();
}

} // namespace

// The image's frame over the view (a fixed aspect): the view outside it
// dimmed, its edge drawn. Takes no input.
class RenderFrameOverlay : public QWidget {
public:
  explicit RenderFrameOverlay(QWidget* view) : QWidget(view) {
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setAttribute(Qt::WA_NoSystemBackground);
    setObjectName(QStringLiteral("renderImageFrame"));
  }
  void setFrame(const QRectF& frame) {
    if (frame != m_frame) {
      m_frame = frame;
      update();
    }
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QPainterPath outside;
    outside.addRect(QRectF(rect()));
    QPainterPath inside;
    inside.addRect(m_frame);
    painter.fillPath(outside.subtracted(inside), QColor(0, 0, 0, 60));
    painter.setPen(QPen(themeColor(ColorRole::Handle, false), 1.5, Qt::DashLine)); // the handles' orange
    painter.drawRect(m_frame.adjusted(0.5, 0.5, -0.5, -0.5));
  }

private:
  QRectF m_frame;
};

// The final render shown in the view itself (the Render workspace,
// mitcad#2013): the image as it refines, in its frame over the live view.
// Takes no input.
class RenderViewPreview : public QWidget {
public:
  explicit RenderViewPreview(QWidget* view) : QWidget(view) {
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setObjectName(QStringLiteral("renderImageInView"));
  }
  void setImage(const QImage& image) {
    m_image = image;
    update();
  }

protected:
  void paintEvent(QPaintEvent*) override {
    if (m_image.isNull()) {
      return;
    }
    QPainter painter(this);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    const QRectF frame = render::imageFrame(QSizeF(size()), QSizeF(m_image.size()));
    painter.drawImage(frame, m_image);
  }

private:
  QImage m_image;
};

RenderImagePanel::RenderImagePanel(DocumentHost& host, OcctViewer& viewer, QWidget* parent)
    : QWidget(parent), m_host(host), m_viewer(viewer) {
  setObjectName(QStringLiteral("renderImagePanel"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  // The settings beside the preview in the window; one column in the
  // workspace's panel, the image in the view (setInView).
  m_columns = new QBoxLayout(QBoxLayout::LeftToRight);
  layout->addLayout(m_columns);
  auto* settings = new QVBoxLayout;
  m_columns->addLayout(settings);
  const auto group = [settings](const QString& title) {
    auto* box = new QGroupBox(title);
    mac::styleSection(box);
    auto* form = new QFormLayout(box);
    settings->addWidget(box);
    return form;
  };
  const auto spin = [this](const QString& field, int low, int high, const QString& suffix, const QString& tip) {
    auto* box = new QSpinBox;
    box->setObjectName(QStringLiteral("renderImage_") + field);
    box->setRange(low, high);
    box->setSuffix(suffix);
    box->setKeyboardTracking(false);
    box->setToolTip(tip);
    connect(box, &QSpinBox::valueChanged, this, [this, field](int value) {
      if (!m_building) {
        change(field, value);
      }
    });
    return box;
  };
  const auto check = [this](const QString& field, const QString& text, const QString& tip) {
    auto* box = new QCheckBox(text);
    box->setToolTip(tip);
    connect(box, &QCheckBox::toggled, this, [this, field](bool on) {
      if (!m_building) {
        change(field, on);
      }
    });
    return box;
  };
  const auto choice = [this](const QString& field, const QVector<std::pair<QString, QString>>& items) {
    auto* box = new QComboBox;
    box->setObjectName(QStringLiteral("renderImage_") + field);
    for (const auto& [id, text] : items) {
      box->addItem(text, id);
    }
    connect(box, &QComboBox::currentIndexChanged, this, [this, field, box](int index) {
      if (!m_building && index >= 0) {
        change(field, box->itemData(index).toString());
      }
    });
    return box;
  };

  QFormLayout* image = group(tr("Image"));
  m_camera = new QComboBox;
  m_camera->setObjectName(QStringLiteral("renderImage_camera"));
  m_camera->setToolTip(tr("What the image shows: the view as it is now, a named view or a shot of the design"));
  image->addRow(tr("Camera"), m_camera);
  connect(m_camera, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_building) {
      qDebug().noquote() << QStringLiteral("Render image camera %1")
                                .arg(m_camera->currentData().toString().isEmpty() ? QStringLiteral("current view")
                                                                                   : m_camera->currentText());
      updateFrame();
    }
  });
  m_preset = new QComboBox;
  m_preset->addItem(tr("Custom"));
  for (const SizePreset& preset : kPresets) {
    const QString size = QStringLiteral("%1 × %2").arg(preset.width).arg(preset.height);
    m_preset->addItem(preset.name != nullptr ? QStringLiteral("%1 (%2)").arg(size, tr(preset.name)) : size);
  }
  m_preset->setToolTip(tr("A common image size; it fixes the aspect"));
  image->addRow(tr("Size"), m_preset);
  connect(m_preset, &QComboBox::currentIndexChanged, this, &RenderImagePanel::choosePreset);
  m_width = spin(QStringLiteral("width"), 16, 16384, QStringLiteral(" px"), tr("The image's width in pixels"));
  image->addRow(tr("Width"), m_width);
  m_height = spin(QStringLiteral("height"), 16, 16384, QStringLiteral(" px"),
                  tr("The image's height in pixels, for a fixed aspect"));
  image->addRow(tr("Height"), m_height);
  m_aspect = choice(QStringLiteral("aspect"),
                    {{QStringLiteral("view"), tr("From the View")}, {QStringLiteral("fixed"), tr("Fixed")}});
  m_aspect->setToolTip(tr("As high as the view is in proportion, or a fixed width × height"));
  image->addRow(tr("Aspect"), m_aspect);

  QFormLayout* quality = group(tr("Quality"));
  m_samples = spin(QStringLiteral("samples"), 1, 65536, QString(),
                   tr("Samples per pixel: more give less noise and take longer"));
  quality->addRow(tr("Samples"), m_samples);
  m_timeLimit = new QDoubleSpinBox;
  m_timeLimit->setRange(0.0, 86400.0);
  m_timeLimit->setDecimals(1);
  m_timeLimit->setSingleStep(10.0);
  m_timeLimit->setSuffix(QStringLiteral(" s"));
  m_timeLimit->setSpecialValueText(tr("None"));
  m_timeLimit->setKeyboardTracking(false);
  m_timeLimit->setToolTip(tr("Stop after this time even before all samples are done"));
  connect(m_timeLimit, &QDoubleSpinBox::valueChanged, this, [this](double seconds) {
    if (!m_building) {
      change(QStringLiteral("time_limit"), seconds);
    }
  });
  quality->addRow(tr("Time limit"), m_timeLimit);
  m_denoise = check(QStringLiteral("denoise"), tr("Denoise"), tr("Removes the remaining noise once the samples are done"));
  quality->addRow(m_denoise);

  QFormLayout* file = group(tr("File"));
  m_format = choice(QStringLiteral("format"), {{QStringLiteral("png"), tr("PNG")},
                                               {QStringLiteral("png16"), tr("PNG, 16 bits per channel")},
                                               {QStringLiteral("jpeg"), tr("JPEG")},
                                               {QStringLiteral("exr"), tr("OpenEXR (linear light)")}});
  m_format->setToolTip(tr("PNG and JPEG as the view shows the render; OpenEXR in linear light"));
  file->addRow(tr("Format"), m_format);
  m_quality = spin(QStringLiteral("quality"), 1, 100, QString(), tr("JPEG's quality: higher is larger and finer"));
  file->addRow(tr("JPEG quality"), m_quality);
  m_transparent = check(QStringLiteral("transparent"), tr("Transparent background"),
                        tr("Only the bodies and their shadows, with an alpha channel; not for JPEG"));
  file->addRow(m_transparent);
  // The shown annotations drawn over the saved image (mitcad#649,
  // mitcad#702); the application's choice, not the design's.
  m_measurements = new QCheckBox(tr("Annotations"));
  m_measurements->setChecked(true);
  connect(m_measurements, &QCheckBox::toggled, this, [](bool on) {
    qDebug().noquote() << QStringLiteral("Render image measurements %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  file->addRow(m_measurements);

  // Render All Shots (mitcad#2013): in the Render workspace only.
  m_batchBox = new QGroupBox(tr("Shots"));
  mac::styleSection(m_batchBox);
  auto* batch = new QFormLayout(m_batchBox);
  auto* folderRow = new QHBoxLayout;
  m_folder = new QLineEdit;
  m_folder->setObjectName(QStringLiteral("renderImage_folder"));
  m_folder->setToolTip(tr("Where Render All Shots saves the images; the design's folder when empty"));
  m_browseFolder = new QPushButton(tr("Browse…"));
  m_browseFolder->setAutoDefault(false);
  folderRow->addWidget(m_folder, 1);
  folderRow->addWidget(m_browseFolder);
  batch->addRow(tr("Folder"), folderRow);
  connect(m_folder, &QLineEdit::editingFinished, this, [this] { setOutputFolder(m_folder->text().trimmed()); });
  connect(m_browseFolder, &QPushButton::clicked, this, [this] {
    const QString folder = dialogDirectory(this, tr("Folder for the Shots' Images"), outputFolder());
    if (!folder.isEmpty()) {
      setOutputFolder(folder);
    }
  });
  // Render All Shots itself is the workspace's (its Output group).
  m_batchCount = new QLabel;
  m_batchCount->setObjectName(QStringLiteral("renderImage_batchCount"));
  batch->addRow(m_batchCount);
  m_results = new QListWidget;
  m_results->setObjectName(QStringLiteral("renderImage_results"));
  m_results->setMaximumHeight(120);
  batch->addRow(m_results);
  // First in the workspace's panel, so that it is in sight above the
  // image's settings.
  settings->insertWidget(0, m_batchBox);
  m_batchBox->hide();
  m_results->hide(); // until there are results
  settings->addStretch(1);

  auto* result = new QVBoxLayout;
  m_columns->addLayout(result, 1);
  m_preview = new QLabel;
  m_preview->setObjectName(QStringLiteral("renderImagePreview"));
  m_preview->setMinimumSize(kPreviewSize);
  m_preview->setAlignment(Qt::AlignCenter);
  m_preview->setFrameShape(QFrame::StyledPanel);
  mac::stylePreview(m_preview);
  m_preview->setText(tr("Render shows the image here as it refines."));
  m_preview->setWordWrap(true);
  result->addWidget(m_preview, 1);
  m_progress = new QProgressBar;
  m_progress->setRange(0, 1);
  m_progress->setValue(0);
  m_progress->setFormat(tr("%v of %m samples"));
  result->addWidget(m_progress);
  m_status = new QLabel;
  m_status->setWordWrap(true);
  result->addWidget(m_status);
  m_message = new QLabel;
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  result->addWidget(m_message);

  m_buttons = new QDialogButtonBox;
  m_render = new QPushButton(themeIcon(QStringLiteral("render-image")), tr("Render"));
  m_render->setToolTip(tr("Renders the image in the background; MitCad stays usable"));
  m_cancel = new QPushButton(tr("Cancel"));
  m_cancel->setToolTip(tr("Stops the render"));
  m_save = new QPushButton(tr("Save…"));
  m_save->setObjectName(QStringLiteral("renderImageSave"));
  m_save->setToolTip(tr("Saves the rendered image"));
  // Render and Cancel (which stops the render) in the platform's order
  // (mitcad#3027); the box's rejected() closes nothing: Cancel only stops.
  m_buttons->addButton(m_render, QDialogButtonBox::AcceptRole);
  m_buttons->addButton(m_cancel, QDialogButtonBox::RejectRole);
  m_buttons->addButton(m_save, QDialogButtonBox::ActionRole);
  layout->addWidget(m_buttons);
  connect(m_render, &QPushButton::clicked, this, &RenderImagePanel::startRender);
  connect(m_cancel, &QPushButton::clicked, this, &RenderImagePanel::cancelRender);
  connect(m_save, &QPushButton::clicked, this, &RenderImagePanel::save);

  m_job = new render::FinalRender(this);
  connect(m_job, &render::FinalRender::ready, this, [](const QString& renderer) {
    qDebug().noquote() << QStringLiteral("Render image worker ready: %1").arg(renderer);
  });
  connect(m_job, &render::FinalRender::progress, this, &RenderImagePanel::showProgress);
  connect(m_job, &render::FinalRender::preview, this,
          [this](const QString& path, int samples) {
            qDebug().noquote() << QStringLiteral("Render image preview (%1 samples)").arg(samples);
            showPreview(path);
          });
  connect(m_job, &render::FinalRender::warning, this, [this](const QString& text) {
    qWarning().noquote() << QStringLiteral("Render image warning: %1").arg(logname::text(text));
    m_message->setText(text);
  });
  connect(m_job, &render::FinalRender::finished, this,
          [this](const QString& path, const QSize& size, int samples, double seconds) {
            setRendering(false);
            qInfo().noquote() << QStringLiteral("Render image done: %1 x %2, %3 samples in %4 s")
                                     .arg(size.width())
                                     .arg(size.height())
                                     .arg(samples)
                                     .arg(seconds, 0, 'f', 2);
            // The design's newest render now, for both panels (mitcad#4089):
            // showFinished() shows it here and in the other panel.
            render::FinishedImage image;
            image.folder = m_dir;
            image.path = path;
            image.preview = m_dir ? m_dir->filePath(QStringLiteral("preview.png")) : QString();
            image.format = m_imageFormat;
            image.view = m_finalView;
            image.size = size;
            image.samples = samples;
            image.seconds = seconds;
            image.finished = QDateTime::currentDateTime();
            image.currentView = m_renderCurrentView && !m_batchActive;
            if (m_last) {
              m_last->set(std::move(image));
            }
            if (m_batchActive) {
              // Render All Shots: saved into the folder, then the next one.
              const QString name = m_documentName.isEmpty() ? tr("Render") : m_documentName;
              const QString target = QDir(m_batchFolder).filePath(
                  QStringLiteral("%1-%2.%3")
                      .arg(fileNamePart(name), fileNamePart(m_batchItem.name),
                           render::outputExtension(m_imageFormat)));
              QString error;
              const render::FinishedImage* shot = offered();
              if (shot == nullptr) {
                error = QStringLiteral("there is no finished render");
              }
              if (shot != nullptr && writeImage(*shot, target, error)) {
                m_batchWritten << target; // finishShot logs "<id> saved as <path>"
                finishShot(tr("saved as %1").arg(QDir::toNativeSeparators(target)));
              } else {
                qWarning().noquote() << QStringLiteral("Render all shots: %1 not saved: %2")
                                            .arg(m_batchItem.id, logname::text(error));
                finishShot(tr("not saved: the folder cannot be written"));
              }
            }
          });
  // Without a preview yet, the preview says why there is none.
  const auto noImage = [this](const QString& text) {
    if (m_preview->pixmap().isNull()) {
      m_preview->setText(text);
    }
  };
  connect(m_job, &render::FinalRender::failed, this, [this, noImage](const QString& reason) {
    // A picked render worker that did not start or speaks another protocol
    // version (mitcad#1332): the shipped one renders the same job.
    if (m_workerPicked && !m_job->greeted() && m_dir) {
      m_workerPicked = false;
      m_host.showStatus(render::pickedWorkerFailed(m_worker, reason) + QLatin1Char('.'), NoticeLevel::Warning);
      m_worker = render::RenderClient::workerPath();
      if (m_job->start(m_worker, m_jobSpec, m_dir->filePath(QStringLiteral("job.json")))) {
        qInfo().noquote() << QStringLiteral("Render image started again with %1 (pid %2)")
                                 .arg(m_worker)
                                 .arg(m_job->processId());
      }
      return; // a worker that cannot start fails again, as the shipped one
    }
    setRendering(false);
    noImage(tr("No image."));
    m_status->clear();
    m_message->setText(tr("The render failed: %1.").arg(reason));
    qWarning().noquote() << QStringLiteral("Render image failed: %1").arg(logname::text(reason));
    if (m_batchActive) {
      finishShot(tr("failed"));
    }
  });
  connect(m_job, &render::FinalRender::cancelled, this, [this, noImage] {
    setRendering(false);
    noImage(tr("Canceled."));
    m_status->setText(tr("Canceled."));
    qInfo().noquote() << "Render image cancelled";
  });
  // The image in the view goes once the camera moves on after the render.
  connect(&m_viewer, &OcctViewer::viewChanged, this, [this] {
    if (m_viewImage && m_viewImage->isVisible() && !isRendering() && !m_batchRunning) {
      clearViewImage();
    }
  });
  m_viewerFilter.install(&m_viewer);
  // The design window's newest render, shared with its other panel
  // (mitcad#4089): a render finished in either shows in both.
  m_last = &render::LastRender::of(m_viewer);
  m_last->watch(this, [this] { showFinished(); });
  setRendering(false);
  showFinished(); // a render the other panel finished before this one was made
  // The places are logged again when the panel moves in its window: in the
  // Render workspace the Ready to Render findings above it grow with the
  // check's words and push it down (the UI tests click the logged places).
  new PlaceWatcher(this, [this] { logLayout(); });
  // Filled by refresh() when it is first shown (the model may not hold a
  // design yet while the window is made).
}

RenderImagePanel::~RenderImagePanel() {
  if (m_frame) {
    m_frame->deleteLater();
  }
  if (m_viewImage) {
    m_viewImage->deleteLater();
  }
}

bool RenderImagePanel::eventFilter(QObject* watched, QEvent* event) {
  if (watched == &m_viewer && event->type() == QEvent::Resize) {
    m_building = true;
    m_height->setValue(render::outputSize(m_settings.value(QStringLiteral("output")).toObject(), viewAspect()).height());
    m_building = false;
    updateFrame();
    if (m_viewImage) {
      m_viewImage->setGeometry(m_viewer.rect());
    }
  }
  return QWidget::eventFilter(watched, event);
}

QJsonValue RenderImagePanel::value(const QString& field) const {
  return m_settings.value(QStringLiteral("output")).toObject().value(field);
}

void RenderImagePanel::setDocument(const QString& folder, const QString& name) {
  m_documentFolder = folder;
  m_documentName = name;
  m_folder->setPlaceholderText(folder.isEmpty() ? tr("Save the design first, or choose a folder")
                                                : QDir::toNativeSeparators(folder));
}

void RenderImagePanel::setInView(bool inView) {
  m_inView = inView;
  m_preview->setVisible(!inView);
  m_batchBox->setVisible(inView);
  m_columns->setDirection(inView ? QBoxLayout::TopToBottom : QBoxLayout::LeftToRight);
  if (!inView) {
    clearViewImage();
  }
  m_logged.clear();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

QString RenderImagePanel::outputFolder() const {
  const QString chosen = m_folder->text().trimmed();
  return chosen.isEmpty() ? m_documentFolder : chosen;
}

void RenderImagePanel::setOutputFolder(const QString& folder) {
  if (m_folder->text() != folder) {
    m_folder->setText(folder);
  }
  qDebug().noquote() << QStringLiteral("Render image folder %1").arg(folder.isEmpty() ? QStringLiteral("(the design's)") : folder);
}

void RenderImagePanel::setShot(const QString& id) {
  for (int i = 0; i < m_camera->count(); ++i) {
    const bool shot = m_camera->itemData(i, kKindRole).toString() == QLatin1String("shot");
    if ((id.isEmpty() && i == 0) || (shot && m_camera->itemData(i).toString() == id)) {
      if (i != m_camera->currentIndex()) {
        m_camera->setCurrentIndex(i); // logs the camera
      }
      return;
    }
  }
}

QList<QPair<QString, QString>> RenderImagePanel::standardViews() {
  return {{QStringLiteral("front"), tr("Front")}, {QStringLiteral("back"), tr("Back")},
          {QStringLiteral("left"), tr("Left")},   {QStringLiteral("right"), tr("Right")},
          {QStringLiteral("top"), tr("Top")},     {QStringLiteral("bottom"), tr("Bottom")},
          {QStringLiteral("home"), tr("Home")}};
}

void RenderImagePanel::setWorkspaceShown(bool shown) {
  if (shown == m_workspaceShown) {
    return;
  }
  m_workspaceShown = shown;
  if (!shown) {
    // The view is the user's again: a running Render All Shots goes on
    // without drawing over it.
    clearViewImage();
    if (m_batchRunning) {
      qInfo().noquote() << "Render all shots goes on in the background";
      showBatchStatus();
    }
  }
}

QString RenderImagePanel::shotName(const QString& id) const {
  for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
    if (value.toObject().value(QStringLiteral("id")).toString() == id) {
      return value.toObject().value(QStringLiteral("name")).toString();
    }
  }
  return id;
}

bool RenderImagePanel::isRendering() const { return m_waiting || m_job->isRunning(); }

void RenderImagePanel::refresh() {
  if (m_host.modelHeld()) {
    // Once, when no job holds the model (mitcad#6319): an open command's
    // preview may compute while a setting is changed here.
    if (!m_refreshWaits) {
      m_refreshWaits = true;
      m_host.whenIdle(this, [this] {
        m_refreshWaits = false;
        refresh();
      });
    }
    return;
  }
  try {
    m_settings = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("render_settings")}});
  } catch (const std::exception& e) {
    m_message->setText(mitcad::modelMessage(e.what()));
    return;
  }
  m_building = true;
  // The named views and the shots (mitcad#2013), keeping the chosen one
  // while it is there.
  const QString chosen = m_camera->currentData().toString();
  const QString chosenKind = m_camera->currentData(kKindRole).toString();
  m_camera->clear();
  m_camera->addItem(tr("Current View"), QString());
  for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
    const QJsonObject shot = value.toObject();
    m_camera->addItem(tr("Shot: %1").arg(shot.value(QStringLiteral("name")).toString()),
                      shot.value(QStringLiteral("id")).toString());
    m_camera->setItemData(m_camera->count() - 1, QStringLiteral("shot"), kKindRole);
  }
  try {
    for (const QJsonValue& view : m_host.model().queryArray(QStringLiteral("named_views"))) {
      const QString name = view.toObject().value(QStringLiteral("name")).toString();
      m_camera->addItem(name, name);
      m_camera->setItemData(m_camera->count() - 1, QStringLiteral("view"), kKindRole);
    }
  } catch (const std::exception&) {
    // No named views: the current view and the shots only.
  }
  int index = 0;
  for (int i = 1; i < m_camera->count() && !chosen.isEmpty(); ++i) {
    if (m_camera->itemData(i).toString() == chosen && m_camera->itemData(i, kKindRole).toString() == chosenKind) {
      index = i;
    }
  }
  m_camera->setCurrentIndex(index);
  const int width = value(QStringLiteral("width")).toInt();
  const int height = value(QStringLiteral("height")).toInt();
  const bool fixed = value(QStringLiteral("aspect")).toString() == QLatin1String("fixed");
  m_width->setValue(width);
  // With the view's aspect, the height the view gives.
  m_height->setValue(render::outputSize(m_settings.value(QStringLiteral("output")).toObject(), viewAspect()).height());
  m_aspect->setCurrentIndex(m_aspect->findData(value(QStringLiteral("aspect")).toString()));
  int preset = 0;
  for (int i = 0; fixed && i < static_cast<int>(std::size(kPresets)); ++i) {
    if (kPresets[i].width == width && kPresets[i].height == height) {
      preset = i + 1;
    }
  }
  m_preset->setCurrentIndex(preset);
  m_samples->setValue(value(QStringLiteral("samples")).toInt());
  m_timeLimit->setValue(value(QStringLiteral("time_limit")).toDouble());
  m_denoise->setChecked(value(QStringLiteral("denoise")).toBool());
  m_transparent->setChecked(value(QStringLiteral("transparent")).toBool());
  m_format->setCurrentIndex(m_format->findData(value(QStringLiteral("format")).toString()));
  m_quality->setValue(value(QStringLiteral("quality")).toInt());
  m_building = false;
  updateEnabled();
  updateFrame();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void RenderImagePanel::updateEnabled() {
  const bool fixed = value(QStringLiteral("aspect")).toString() == QLatin1String("fixed");
  const QString format = value(QStringLiteral("format")).toString();
  m_height->setEnabled(fixed);
  m_quality->setEnabled(format == QLatin1String("jpeg"));
  m_transparent->setEnabled(format != QLatin1String("jpeg"));
}

void RenderImagePanel::change(const QString& field, const QJsonValue& value) {
  if (m_host.modelHeld()) {
    m_host.whenIdle(this, [this, field, value] { change(field, value); });
    return;
  }
  if (!m_host.canChangeModel()) {
    m_message->setText(m_host.changeBlockedReason());
    qDebug().noquote() << "Render settings: finish the command or the sketch first";
    refresh();
    return;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_render_settings")},
                            {QStringLiteral("output"), QJsonObject{{field, value}}}};
  const QString text = value.isDouble() ? number(value.toDouble())
                       : value.isBool() ? (value.toBool() ? QStringLiteral("true") : QStringLiteral("false"))
                                        : value.toString();
  const QString key = QStringLiteral("output.%1").arg(field);
  if (m_host.runModelCommand(command)) {
    m_message->clear();
    qDebug().noquote() << QStringLiteral("Render setting %1 = %2").arg(key, text);
  } else {
    m_message->setText(mitcad::modelMessage(m_host.lastError()));
    qDebug().noquote() << QStringLiteral("Render setting %1 = %2 refused: %3")
                              .arg(key, text, logname::text(m_host.lastError()));
  }
  refresh();
}

void RenderImagePanel::choosePreset(int index) {
  if (m_building || index <= 0 || index > static_cast<int>(std::size(kPresets))) {
    return;
  }
  if (m_host.modelHeld()) {
    m_host.whenIdle(this, [this, index] { choosePreset(index); });
    return;
  }
  if (!m_host.canChangeModel()) {
    m_message->setText(m_host.changeBlockedReason());
    refresh();
    return;
  }
  const SizePreset& preset = kPresets[index - 1];
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_render_settings")},
                            {QStringLiteral("output"), QJsonObject{{QStringLiteral("width"), preset.width},
                                                                   {QStringLiteral("height"), preset.height},
                                                                   {QStringLiteral("aspect"), QStringLiteral("fixed")}}}};
  if (m_host.runModelCommand(command)) {
    m_message->clear();
    qDebug().noquote() << QStringLiteral("Render setting output.size = %1 x %2").arg(preset.width).arg(preset.height);
  } else {
    m_message->setText(mitcad::modelMessage(m_host.lastError()));
  }
  refresh();
}

double RenderImagePanel::viewAspect() const {
  return m_viewer.height() > 0 ? static_cast<double>(m_viewer.width()) / m_viewer.height() : 1.0;
}

void RenderImagePanel::updateFrame() {
  const bool fixed = value(QStringLiteral("aspect")).toString() == QLatin1String("fixed");
  const bool current = m_camera->currentData().toString().isEmpty();
  if (!isVisible() || !fixed || !current) {
    if (m_frame && m_frame->isVisible()) {
      m_frame->hide();
      qDebug().noquote() << "Render image frame hidden";
    }
    return;
  }
  if (!m_frame) {
    m_frame = new RenderFrameOverlay(&m_viewer);
  }
  const QRectF frame = render::imageFrame(QSizeF(m_viewer.size()),
                                          QSizeF(value(QStringLiteral("width")).toInt(),
                                                 value(QStringLiteral("height")).toInt()));
  const bool shown = m_frame->isVisible();
  const QRect before = m_frame->geometry();
  m_frame->setGeometry(m_viewer.rect());
  m_frame->setFrame(frame);
  m_frame->show();
  m_frame->raise();
  // In the main window's coordinates, as the view's area is logged.
  const QPoint corner = m_viewer.mapTo(m_viewer.window(), frame.topLeft().toPoint());
  const QString line = QStringLiteral("Render image frame %1 %2 %3 %4")
                           .arg(corner.x())
                           .arg(corner.y())
                           .arg(qRound(frame.width()))
                           .arg(qRound(frame.height()));
  if (!shown || before != m_frame->geometry() || line != m_frame->property("logged").toString()) {
    m_frame->setProperty("logged", line);
    qDebug().noquote() << line;
  }
}

void RenderImagePanel::setRendering(bool rendering) {
  // Render All Shots between two rows: still running, still cancellable.
  m_render->setEnabled(!rendering && !m_batchRunning);
  m_cancel->setEnabled(rendering || m_batchRunning);
  m_save->setEnabled(!rendering && offered() != nullptr);
  updateEnabled();
  emit renderingChanged(rendering);
}

const render::FinishedImage* RenderImagePanel::offered() const {
  if (!m_last || m_shown == 0 || m_last->image().number != m_shown) {
    return nullptr;
  }
  return &m_last->image();
}

void RenderImagePanel::updateSave() { m_save->setEnabled(!isRendering() && offered() != nullptr); }

void RenderImagePanel::showFinished() {
  // A render of this panel's own runs: it shows that one (and offers it
  // once it is done).
  if (!m_last || isRendering()) {
    return;
  }
  const render::FinishedImage& image = m_last->image();
  if (image.number == 0 || image.number == m_shown) {
    return;
  }
  m_shown = image.number;
  const bool own = m_dir != nullptr && image.folder == m_dir;
  m_progress->setRange(0, std::max(1, image.samples));
  m_progress->setValue(image.samples);
  m_status->setText(tr("Done: %1 × %2 pixels, %3 samples in %4.")
                        .arg(image.size.width())
                        .arg(image.size.height())
                        .arg(image.samples)
                        .arg(duration(image.seconds)));
  if (own) {
    showPreview(image.preview); // in the view, in the Render workspace
  } else {
    // The other panel's render: in the preview of the window, never over
    // the view (the Render workspace is closed while Render Image shows).
    m_message->clear();
    if (!m_inView) {
      showPreview(image.preview);
    }
  }
  updateSave();
  qDebug().noquote() << QStringLiteral("Render image shows %1%2")
                            .arg(render::describeRender(image),
                                 own ? QString() : QStringLiteral(" (made in the other render panel)"));
}

void RenderImagePanel::startRender() {
  if (isRendering() || m_batchRunning) {
    return;
  }
  m_message->clear();
  m_shown = 0; // the render to come is shown, not the last one
  m_waiting = true;
  setRendering(true);
  m_status->setText(tr("Waiting for the design…"));
  // The bodies' triangulations are read only while no job computes them.
  m_host.whenIdle(this, [this] { renderScene(); });
}

void RenderImagePanel::renderScene() {
  if (!m_waiting) {
    return; // cancelled meanwhile
  }
  m_waiting = false;
  refresh();
  const QJsonObject output = m_settings.value(QStringLiteral("output")).toObject();
  const double aspect = viewAspect();
  const QSize size = render::outputSize(output, aspect);
  render::Camera camera;
  const QString named = m_camera->currentData().toString();
  const bool shot = m_camera->currentData(kKindRole).toString() == QLatin1String("shot");
  const QString cameraName = named.isEmpty() ? QStringLiteral("current view") : shot ? shotName(named) : named;
  bool found = named.isEmpty();
  if (named.isEmpty()) {
    const occ::handle<Graphic3d_Camera>& view = m_viewer.viewCamera();
    camera.eye = xyz(view->Eye().XYZ());
    camera.target = xyz(view->Center().XYZ());
    camera.up = xyz(view->Up().XYZ());
    camera.perspective = !view->IsOrthographic();
    camera.halfHeight = view->ViewDimensions().Y() / 2.0;
    camera.aspect = aspect;
    // About the group it looks at, by the view's own direction, exact also
    // halfway to a part far away (mitcad#7852).
    if (const std::optional<RenderedGroup> group = renderedGroup(*view, m_viewer.viewGroups(), size.height())) {
      render::frameGroup(camera, *group);
    }
  } else if (shot) {
    // A shot keeps its camera as a named view does (mitcad#2013).
    for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
      if (value.toObject().value(QStringLiteral("id")).toString() == named) {
        camera = render::namedViewCamera(value.toObject(), static_cast<double>(size.width()) / size.height());
        found = true;
      }
    }
  } else {
    for (const QJsonValue& view : m_host.model().queryArray(QStringLiteral("named_views"))) {
      if (view.toObject().value(QStringLiteral("name")).toString() == named) {
        camera = render::namedViewCamera(view.toObject(), static_cast<double>(size.width()) / size.height());
        found = true;
      }
    }
  }
  if (!found) {
    setRendering(false);
    m_message->setText(shot ? tr("That shot is gone.") : tr("There is no named view %1.").arg(named));
    return;
  }
  // The camera the image is made with: a named view's as the `named_views`
  // query gives it now, also after the view was edited (mitcad#5507,
  // tools/ui-scripts/named-view-angles-uses.mitcad-ui).
  qDebug().noquote() << QStringLiteral("Render image view: %1, eye %2, target %3, up %4, %5, height %6")
                            .arg(cameraName, pointText(camera.eye), pointText(camera.target), pointText(camera.up),
                                 camera.perspective ? QStringLiteral("perspective") : QStringLiteral("orthographic"))
                            .arg(camera.halfHeight * 2.0, 0, 'f', 3);
  // A folder of its own for each render (a finished image stays until the
  // next one).
  m_dir = std::make_shared<QTemporaryDir>();
  if (!m_dir->isValid()) {
    setRendering(false);
    m_message->setText(tr("No temporary folder for the render: %1.").arg(m_dir->errorString()));
    return;
  }
  // The shown bodies and decals (render/ShownScene.cpp, shared with Export
  // Turntable's rendered frames, mitcad#2523), or those of the shot's
  // Display State (mitcad#5547), about the group of them the camera looks at
  // where it is far from the design's origin (mitcad#7853).
  const QString scenePath = m_dir->filePath(QStringLiteral("scene.glb"));
  render::ShownScene shown;
  render::Origin origin{};
  std::string error;
  bool gone = false;
  bool written = readScene(shot ? shotDisplayState(named) : QString(), m_dir->path(), shown, error, gone);
  if (written) {
    render::frameGroup(camera, size, shown.groups);
    origin = render::originOf(camera, shown.box);
    written = render::writeShownScene(shown, origin, scenePath, error);
  }
  if (!written) {
    setRendering(false);
    m_message->setText(tr("The scene cannot be written: %1.").arg(mitcad::modelMessage(QString::fromStdString(error))));
    return;
  }
  m_renderCurrentView = named.isEmpty();
  startJob(camera, size, m_settings, scenePath, origin, cameraName, shown.bodies);
  QStringList notes;
  if (gone) {
    notes << tr("The shot's Display State was deleted: the image shows what the design shows.");
  }
  if (!shown.missingTextures.isEmpty()) {
    const QString text = shown.missingTextures.join(QStringLiteral("; "));
    qWarning().noquote() << QStringLiteral("Render image textures not drawn: %1").arg(logname::text(text));
    notes << tr("A texture image is not drawn (%1).").arg(text);
  }
  if (!notes.isEmpty()) {
    m_message->setText(notes.join(QLatin1Char(' ')));
  }
}

QString RenderImagePanel::shotDisplayState(const QString& id) const {
  for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
    if (value.toObject().value(QStringLiteral("id")).toString() == id) {
      return value.toObject().value(QStringLiteral("display_state")).toString();
    }
  }
  return QString();
}

bool RenderImagePanel::hasDisplayState(const QString& name) const {
  try {
    for (const QJsonValue& value : m_host.model().queryArray(QStringLiteral("display_states"))) {
      if (value.toObject().value(QStringLiteral("name")).toString() == name) {
        return true;
      }
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Render image: the display states were not read: %1")
                                .arg(logname::text(e.what()));
  }
  return false;
}

bool RenderImagePanel::readScene(const QString& state, const QString& folder, render::ShownScene& read,
                                 std::string& error, bool& gone) const {
  gone = !state.isEmpty() && !hasDisplayState(state);
  if (!state.isEmpty() && !gone) {
    // The state's bodies from the model, without applying it: the design's
    // display and its undo history stay as they are.
    if (!render::readDisplayStateScene(m_host.model(), m_viewer, state, m_documentFolder, folder, read, error)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Render image scene: display state %1, %2 bodies")
                             .arg(state)
                             .arg(static_cast<qulonglong>(read.bodies));
    return true;
  }
  read = render::readShownScene(m_viewer, folder);
  if (gone) {
    qWarning().noquote() << QStringLiteral("Render image scene: the display state %1 is gone, the shown bodies, %2 bodies")
                                .arg(state)
                                .arg(static_cast<qulonglong>(read.bodies));
  } else {
    qInfo().noquote() << QStringLiteral("Render image scene: the shown bodies, %1 bodies")
                             .arg(static_cast<qulonglong>(read.bodies));
  }
  return true;
}

void RenderImagePanel::backgroundOf(const QJsonObject& settings, QColor& top, QColor& bottom) const {
  const QJsonObject background = settings.value(QStringLiteral("background")).toObject();
  if (background.value(QStringLiteral("mode")).toString() == QLatin1String("color")) {
    const QJsonArray rgb = background.value(QStringLiteral("color")).toArray();
    top = bottom = QColor::fromRgbF(static_cast<float>(rgb.at(0).toDouble()), static_cast<float>(rgb.at(1).toDouble()),
                                    static_cast<float>(rgb.at(2).toDouble()));
  } else {
    m_viewer.backgroundColors(top, bottom);
  }
}

void RenderImagePanel::startJob(const render::Camera& camera, const QSize& size, const QJsonObject& settings,
                                const QString& scenePath, const render::Origin& origin, const QString& cameraName,
                                std::size_t bodies) {
  const QJsonObject output = settings.value(QStringLiteral("output")).toObject();
  QColor top;
  QColor bottom;
  backgroundOf(settings, top, bottom);
  m_imageFormat = output.value(QStringLiteral("format")).toString();
  const QString imagePath =
      m_dir->filePath(QStringLiteral("render.%1").arg(render::outputExtension(m_imageFormat)));
  m_finalView = render::finalView(camera, size); // the measurements' projection (mitcad#649)
  QJsonObject job = render::finalJob(settings, m_documentFolder, scenePath, m_finalView, imagePath, top, bottom,
                                     m_dir->filePath(QStringLiteral("preview.png")), origin);
  // The render device of Preferences (mitcad#50).
  job.insert(QStringLiteral("device"), render::renderDeviceChoice());
  m_progress->setRange(0, output.value(QStringLiteral("samples")).toInt(1));
  m_progress->setValue(0);
  m_preview->setPixmap(QPixmap());
  m_preview->setText(tr("Starting the renderer…"));
  if (m_inView) {
    // The image refines in the view itself (mitcad#2013).
    if (!m_viewImage) {
      m_viewImage = new RenderViewPreview(&m_viewer);
    }
    m_viewImage->setGeometry(m_viewer.rect());
    m_viewImage->setImage(QImage());
  }
  m_status->setText(tr("Rendering %1 × %2 pixels…").arg(size.width()).arg(size.height()));
  // The render worker of Preferences (mitcad#1332).
  const render::WorkerChoice worker = render::RenderClient::workerChoice();
  if (!worker.fallback.isEmpty()) {
    m_host.showStatus(worker.fallback + QLatin1Char('.'), NoticeLevel::Warning);
  }
  m_worker = worker.path;
  m_workerPicked = worker.picked;
  m_jobSpec = job;
  if (m_job->start(m_worker, job, m_dir->filePath(QStringLiteral("job.json")))) {
    qInfo().noquote() << QStringLiteral("Render image started: %1 x %2, %3 samples, %4, %5, %6 bodies (pid %7)")
                             .arg(size.width())
                             .arg(size.height())
                             .arg(output.value(QStringLiteral("samples")).toInt())
                             .arg(m_imageFormat, cameraName)
                             .arg(static_cast<qulonglong>(bodies))
                             .arg(m_job->processId());
  }
  setRendering(true);
}

void RenderImagePanel::cancelRender() {
  // Render All Shots stops as a whole: the shots still waiting are left.
  const QList<BatchItem> waiting = m_queue;
  m_queue.clear();
  if (m_batchRunning) {
    for (const BatchItem& item : waiting) {
      m_results->addItem(tr("%1: not rendered").arg(item.name));
    }
    m_results->show();
    // The 2×2 image needs all four.
    m_batchSheet = false;
  }
  if (m_waiting) {
    m_waiting = false;
    setRendering(false);
    m_preview->setText(tr("Canceled."));
    m_status->setText(tr("Canceled."));
    qInfo().noquote() << "Render image cancelled";
    if (m_batchActive) {
      finishShot(tr("canceled"));
    } else if (m_batchRunning) {
      // Cancelled while the batch's scene waited for the design.
      TestSync::singleShot(0, this, [this] { renderNextShot(); });
    }
    return;
  }
  if (m_job->isRunning()) {
    qDebug().noquote() << "Render image cancelling";
    m_status->setText(tr("Canceling…"));
    m_job->cancel();
    if (m_batchActive) {
      finishShot(tr("canceled"));
    }
  }
}

void RenderImagePanel::showProgress(int samples, int total, double seconds, double remaining) {
  m_progress->setRange(0, std::max(1, total));
  m_progress->setValue(std::min(samples, total));
  QString text = tr("%1 of %2 samples, %3").arg(samples).arg(total).arg(duration(seconds));
  if (samples >= total) {
    text += tr(", denoising");
  } else if (remaining >= 0.0) {
    text += tr(", about %1 left").arg(duration(remaining));
  }
  m_status->setText(text);
  qDebug().noquote() << QStringLiteral("Render image progress %1/%2").arg(samples).arg(total);
}

void RenderImagePanel::showPreview(const QString& path) {
  const QImage image(path);
  if (image.isNull()) {
    return;
  }
  if (m_inView && !m_workspaceShown) {
    return; // the Render workspace is left: nothing over the view
  }
  if (m_inView && m_viewImage) {
    const bool shown = m_viewImage->isVisible();
    m_viewImage->setGeometry(m_viewer.rect());
    m_viewImage->setImage(image);
    m_viewImage->show();
    m_viewImage->raise();
    if (!shown) {
      qDebug().noquote() << "Render image in the view";
      emit viewImageShown(true);
    }
    return;
  }
  m_preview->setPixmap(QPixmap::fromImage(
      image.scaled(m_preview->contentsRect().size(), Qt::KeepAspectRatio, Qt::SmoothTransformation)));
}

void RenderImagePanel::clearViewImage() {
  if (m_viewImage && m_viewImage->isVisible()) {
    m_viewImage->hide();
    qDebug().noquote() << "Render image in the view: none";
    emit viewImageShown(false);
  }
}

bool RenderImagePanel::writeImage(const render::FinishedImage& rendered, const QString& target, QString& error) {
  // The shown measurements over it (mitcad#649), through the render's
  // camera; OpenEXR (linear light) as it is.
  const std::vector<MeasurementDisplay>& shown = m_viewer.measurements();
  if (m_measurements->isChecked() && !shown.empty() && rendered.format != QLatin1String("exr")) {
    QImage image(rendered.path);
    const MeasurementProjection project = renderViewProjection(rendered.view);
    if (!image.isNull() && m_viewer.height() > 0) {
      // Labels and arrows in proportion to the picture, as in the view.
      const double scale = std::clamp(static_cast<double>(image.height()) / m_viewer.height(), 0.75, 8.0);
      std::vector<MeasurementShape> shapes;
      for (const MeasurementDisplay& m : shown) {
        shapes.push_back(layoutMeasurement(m, project, scale));
      }
      {
        // In the tone of the render's own background, not the view's
        // (mitcad#902): a light render over a dark view takes near-black.
        const QColor tone = measurementPictureTone(image);
        // Auto's ink against the render itself.
        const MeasurementBackdrop backdrop{image.convertToFormat(QImage::Format_ARGB32), 1.0};
        QPainter painter(&image);
        paintMeasurements(painter, shapes, tone.isValid() ? tone : m_viewer.sketchHaloColor(),
                          measurementFont(font(), scale), scale, &backdrop);
      }
      const int quality = rendered.format == QLatin1String("jpeg") ? value(QStringLiteral("quality")).toInt(90) : -1;
      if (!image.save(target, nullptr, quality)) {
        error = QStringLiteral("the image cannot be written");
        return false;
      }
      // Which render it was (mitcad#4089): its size and when it finished.
      qInfo().noquote() << QStringLiteral("Render image saved %1 with %2 measurement(s) (%3)")
                               .arg(target)
                               .arg(static_cast<int>(shown.size()))
                               .arg(render::describeRender(rendered));
      return true;
    }
  }
  QFile source(rendered.path);
  if (!source.open(QIODevice::ReadOnly) || !copyToFileAtomically(source, target, error)) {
    if (error.isEmpty()) {
      error = source.errorString();
    }
    return false;
  }
  qInfo().noquote() << QStringLiteral("Render image saved %1 (%2)").arg(target, render::describeRender(rendered));
  return true;
}

void RenderImagePanel::save() {
  // A copy: it keeps the render's folder while the file dialog is open,
  // whatever finishes meanwhile.
  const render::FinishedImage* newest = offered();
  if (newest == nullptr || !QFileInfo::exists(newest->path)) {
    return;
  }
  const render::FinishedImage rendered = *newest;
  const QString extension = render::outputExtension(rendered.format);
  const QString filter = rendered.format == QLatin1String("jpeg") ? tr("JPEG images (*.jpg *.jpeg)")
                         : rendered.format == QLatin1String("exr") ? tr("OpenEXR images (*.exr)")
                                                                    : tr("PNG images (*.png)");
  const QString base = m_documentName.isEmpty() ? tr("Render") : m_documentName;
  const QString folder = dialogStartFolder(DialogGroup::Export, m_documentFolder);
  // A render of the view as it is in the Render workspace (mitcad#5432):
  // the next free "<design>-001", "<design>-002", … so that no name has to
  // be typed and none is replaced; a shot's or a named view's render, and
  // Render Image's, propose "<design>" as before.
  const QString name = m_inView && rendered.currentView
                           ? QFileInfo(nextNumberedFile(folder, fileNamePart(base), QStringLiteral("-"), extension))
                                 .fileName()
                           : base + QLatin1Char('.') + extension;
  const QString start = folder.isEmpty() ? name : QDir(folder).filePath(name);
  qDebug().noquote() << QStringLiteral("Render image save dialog: %1").arg(logname::file(name));
  QString path = dialogSaveFileName(this, tr("Save Rendered Image"), start, filter);
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QLatin1Char('.') + extension;
  }
  QString error;
  if (!writeImage(rendered, path, error)) {
    m_message->setText(tr("The image cannot be saved as %1.").arg(QDir::toNativeSeparators(path)));
    qWarning().noquote() << QStringLiteral("Render image not saved: %1: %2").arg(path, logname::text(error));
    return;
  }
  m_message->clear();
  m_status->setText(tr("Saved as %1.").arg(QDir::toNativeSeparators(path)));
}

void RenderImagePanel::renderAllShots() {
  if (isRendering() || m_batchRunning) {
    return;
  }
  if (m_host.modelHeld()) {
    m_host.whenIdle(this, [this] { renderAllShots(); });
    return;
  }
  refresh();
  QList<BatchRow> rows;
  for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
    rows.append({false, value.toObject().value(QStringLiteral("id")).toString()});
  }
  if (rows.isEmpty()) {
    m_results->clear();
    m_results->hide();
    m_message->setText(tr("There are no shots yet: save one in the Frame stage."));
    return;
  }
  renderRows(rows, false);
}

void RenderImagePanel::renderRows(const QList<BatchRow>& rows, bool sheet) {
  if (isRendering() || m_batchRunning) {
    return;
  }
  if (m_host.modelHeld()) {
    m_host.whenIdle(this, [this, rows, sheet] { renderRows(rows, sheet); });
    return;
  }
  if (beforeRenderAll && !beforeRenderAll()) {
    qInfo().noquote() << "Render all shots: not started, the check found a problem";
    return;
  }
  refresh();
  m_queue.clear();
  m_results->clear();
  m_results->hide();
  if (rows.isEmpty()) {
    m_message->setText(tr("Nothing is checked to render: check shots or views in the list."));
    return;
  }
  const QString folder = outputFolder();
  const QFileInfo info(folder);
  if (folder.isEmpty() || !info.isDir() || !info.isWritable()) {
    m_message->setText(folder.isEmpty() ? tr("Choose a folder for the images first, or save the design.")
                                        : tr("The images cannot be saved in that folder: it is not there or not writable."));
    qInfo().noquote() << "Render all shots: no folder to save into";
    return;
  }
  // Each row's camera now, for the image's size now: moving the view, or
  // changing the shots and the settings, while it runs changes none of its
  // images.
  const QJsonObject output = m_settings.value(QStringLiteral("output")).toObject();
  const QSize size = render::outputSize(output, viewAspect());
  const double aspect = static_cast<double>(size.width()) / size.height();
  // The shown bodies, as placed, without components absurdly far from the
  // rest, as Fit; the worker then renders about those bodies, too
  // (mitcad#7847).
  bool leavesOut = false;
  const Bnd_Box box = m_viewer.framedBodiesBox(&leavesOut);
  const auto fitted = [&box, aspect, leavesOut](const gp_Dir& direction, const gp_Dir& up) {
    render::Camera camera = render::fittedCamera(direction, up, box, aspect);
    if (leavesOut) {
      const gp_Pnt low = box.CornerMin();
      const gp_Pnt high = box.CornerMax();
      camera.bounds = render::ViewBounds{{low.X(), low.Y(), low.Z()}, {high.X(), high.Y(), high.Z()}};
    }
    return camera;
  };
  QJsonArray named;
  try {
    named = m_host.model().queryArray(QStringLiteral("named_views"));
  } catch (const std::exception&) {
    // No named views: Home is the default view.
  }
  const QList<QPair<QString, QString>> standard = standardViews();
  for (const BatchRow& row : rows) {
    BatchItem item;
    item.id = row.id;
    bool found = false;
    if (!row.standard) {
      for (const QJsonValue& value : m_settings.value(QStringLiteral("shots")).toArray()) {
        if (value.toObject().value(QStringLiteral("id")).toString() == row.id) {
          item.name = value.toObject().value(QStringLiteral("name")).toString();
          item.camera = render::namedViewCamera(value.toObject(), aspect);
          // Its Display State's bodies (mitcad#5547), taken now as the
          // camera is.
          item.displayState = value.toObject().value(QStringLiteral("display_state")).toString();
          found = true;
        }
      }
    } else {
      for (const auto& [key, shown] : standard) {
        if (key == row.id) {
          item.name = shown;
        }
      }
      gp_Dir direction;
      gp_Dir up;
      if (row.id == QLatin1String("home")) {
        // The design's Home view as it is kept, else the default view (a
        // few degrees off the isometric one) fitted, as Home turns to it.
        for (const QJsonValue& view : named) {
          if (view.toObject().value(QStringLiteral("name")).toString() == QLatin1String("Home")) {
            item.camera = render::namedViewCamera(view.toObject(), aspect);
            found = true;
          }
        }
        if (!found) {
          item.camera = fitted(defaultViewDirection(), defaultViewUp());
          found = true;
        }
      } else if (render::standardViewAxes(row.id, direction, up)) {
        item.camera = fitted(direction, up);
        found = true;
      }
    }
    if (!found || item.name.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Render all shots: %1 left out, no such shot or view").arg(row.id);
      continue;
    }
    m_queue.append(item);
  }
  if (m_queue.isEmpty()) {
    m_message->setText(tr("That shot is gone."));
    return;
  }
  m_message->clear();
  m_batchSettings = m_settings;
  m_batchSize = size;
  m_batchFolder = folder;
  m_batchSheet = sheet && m_queue.size() == 4;
  m_batchWritten.clear();
  m_batchTotal = static_cast<int>(m_queue.size());
  m_batchDone = 0;
  m_batchActive = false;
  m_batchRunning = true;
  emit batchChanged(true);
  qInfo().noquote() << QStringLiteral("Render all shots: %1 shot(s) into %2%3")
                           .arg(m_batchTotal)
                           .arg(folder, m_batchSheet ? QStringLiteral(", with a 2 x 2 image") : QString());
  // The scene once, when no job computes the bodies' triangulations.
  m_shown = 0;
  m_waiting = true;
  setRendering(true);
  m_status->setText(tr("Waiting for the design…"));
  m_host.whenIdle(this, [this] { startBatch(); });
}

void RenderImagePanel::startBatch() {
  if (!m_waiting) {
    return; // cancelled meanwhile
  }
  m_waiting = false;
  const auto failAll = [this](const QString& text, const QString& logged) {
    setRendering(false);
    m_message->setText(text);
    qWarning().noquote() << QStringLiteral("Render all shots: %1").arg(logged);
    for (const BatchItem& item : std::as_const(m_queue)) {
      m_results->addItem(tr("%1: not rendered").arg(item.name));
    }
    m_results->show();
    m_queue.clear();
    renderNextShot(); // the end
  };
  m_batchScene = std::make_shared<QTemporaryDir>();
  if (!m_batchScene->isValid()) {
    failAll(tr("No temporary folder for the render: %1.").arg(m_batchScene->errorString()),
            QStringLiteral("no temporary folder: %1").arg(m_batchScene->errorString()));
    return;
  }
  // The shown bodies and decals once for every row (render/ShownScene.cpp),
  // and the bodies of each Display State the shots name once for theirs
  // (mitcad#5547): edits of the design while it runs do not reach its
  // images. Where the rows' cameras look at groups of bodies absurdly far
  // apart, once about each (mitcad#7853).
  QStringList states;
  for (const BatchItem& item : std::as_const(m_queue)) {
    if (!states.contains(item.displayState)) {
      states << item.displayState;
    }
  }
  QStringList notes;
  QStringList missing;
  int files = 0;
  for (const QString& state : std::as_const(states)) {
    render::ShownScene shown;
    std::string error;
    bool gone = false;
    bool written = readScene(state, m_batchScene->path(), shown, error, gone);
    std::vector<BatchScene> scenes; // of this state's bodies
    for (BatchItem& item : m_queue) {
      if (!written || item.displayState != state) {
        continue;
      }
      render::frameGroup(item.camera, m_batchSize, shown.groups);
      const render::Origin origin = render::originOf(item.camera, shown.box);
      auto scene = std::find_if(scenes.begin(), scenes.end(),
                                [&origin](const BatchScene& made) { return made.origin == origin; });
      if (scene == scenes.end()) {
        const QString path = m_batchScene->filePath(QStringLiteral("scene-%1.glb").arg(files++));
        written = render::writeShownScene(shown, origin, path, error);
        scene = scenes.insert(scenes.end(), BatchScene{path, origin, shown.bodies, gone});
      }
      item.scene = *scene;
    }
    if (!written) {
      const QString why = mitcad::modelMessage(QString::fromStdString(error));
      failAll(tr("The scene cannot be written: %1.").arg(why), QStringLiteral("the scene cannot be written: %1").arg(why));
      return;
    }
    for (const QString& line : std::as_const(shown.missingTextures)) {
      if (!missing.contains(line)) {
        missing << line;
      }
    }
    if (state.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Render all shots: scene written once, %1 bodies")
                               .arg(static_cast<qulonglong>(shown.bodies));
    } else {
      qInfo().noquote() << QStringLiteral("Render all shots: scene of the display state %1 written once, %2 bodies")
                               .arg(state)
                               .arg(static_cast<qulonglong>(shown.bodies));
    }
  }
  if (!missing.isEmpty()) {
    const QString text = missing.join(QStringLiteral("; "));
    qWarning().noquote() << QStringLiteral("Render image textures not drawn: %1").arg(logname::text(text));
    notes << tr("A texture image is not drawn (%1).").arg(text);
  }
  notes.removeDuplicates();
  if (!notes.isEmpty()) {
    m_message->setText(notes.join(QLatin1Char(' ')));
  }
  renderNextShot();
}

void RenderImagePanel::renderNextShot() {
  if (!m_batchRunning) {
    return;
  }
  if (m_queue.isEmpty()) {
    finishBatch();
    return;
  }
  m_batchItem = m_queue.takeFirst();
  m_batchActive = true;
  showBatch();
  m_message->clear();
  m_shown = 0; // the row's render is shown, not the last one
  // Its own folder for the image (kept while it is the newest render); the
  // batch's scene for all.
  m_dir = std::make_shared<QTemporaryDir>();
  if (!m_dir->isValid()) {
    m_message->setText(tr("No temporary folder for the render: %1.").arg(m_dir->errorString()));
    setRendering(false);
    finishShot(tr("failed"));
    return;
  }
  m_renderCurrentView = false;
  // The scene of its Display State, else of the shown bodies (mitcad#5547).
  const BatchScene scene = m_batchItem.scene;
  startJob(m_batchItem.camera, m_batchSize, m_batchSettings, scene.path, scene.origin, m_batchItem.name, scene.bodies);
  if (scene.gone && m_message->text().isEmpty()) {
    m_message->setText(tr("The shot's Display State was deleted: the image shows what the design shows."));
  }
}

void RenderImagePanel::finishBatch() {
  m_batchActive = false;
  if (m_batchSheet) {
    writeSheet();
  }
  m_batchRunning = false;
  m_batchScene.reset();
  setRendering(isRendering()); // Render and Cancel as nothing runs
  showBatch();
  qInfo().noquote() << QStringLiteral("Render all shots done: %1 of %2").arg(m_batchDone).arg(m_batchTotal);
  showBatchStatus();
  updateSave();
  emit batchChanged(false);
}

void RenderImagePanel::writeSheet() {
  // The four images two by two in the rows' order (left to right, top to
  // bottom), each at the image's size; no labels.
  const QString name = m_documentName.isEmpty() ? tr("Render") : m_documentName;
  const QString extension = render::outputExtension(m_imageFormat);
  const QString target =
      QDir(m_batchFolder).filePath(QStringLiteral("%1-%2.%3").arg(fileNamePart(name), tr("4 views"), extension));
  QString problem;
  QList<QImage> parts;
  if (m_imageFormat == QLatin1String("exr")) {
    problem = QStringLiteral("OpenEXR images are not combined");
  } else if (m_batchWritten.size() != 4) {
    problem = QStringLiteral("%1 of the 4 images were saved").arg(m_batchWritten.size());
  } else {
    for (const QString& path : std::as_const(m_batchWritten)) {
      const QImage part(path);
      if (part.isNull()) {
        problem = QStringLiteral("%1 cannot be read").arg(path);
        break;
      }
      parts << part;
    }
  }
  if (!problem.isEmpty()) {
    m_results->addItem(tr("2 × 2 image: not saved"));
    m_results->show();
    qWarning().noquote() << QStringLiteral("Render all shots: 2 x 2 image not saved: %1").arg(logname::text(problem));
    return;
  }
  const QSize cell = parts.first().size();
  const bool deep = m_imageFormat == QLatin1String("png16");
  const bool alpha = std::any_of(parts.begin(), parts.end(), [](const QImage& part) { return part.hasAlphaChannel(); });
  const QImage::Format format = deep ? (alpha ? QImage::Format_RGBA64 : QImage::Format_RGBX64)
                                     : (alpha ? QImage::Format_ARGB32 : QImage::Format_RGB32);
  QImage sheet(cell.width() * 2, cell.height() * 2, format);
  sheet.fill(Qt::transparent);
  {
    QPainter painter(&sheet);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    for (int i = 0; i < 4; ++i) {
      const QRect place(QPoint((i % 2) * cell.width(), (i / 2) * cell.height()), cell);
      painter.drawImage(place, parts.at(i));
    }
  }
  const int quality =
      m_imageFormat == QLatin1String("jpeg")
          ? m_batchSettings.value(QStringLiteral("output")).toObject().value(QStringLiteral("quality")).toInt(90)
          : -1;
  if (!sheet.save(target, nullptr, quality)) {
    m_results->addItem(tr("2 × 2 image: not saved: the folder cannot be written"));
    m_results->show();
    qWarning().noquote() << QStringLiteral("Render all shots: 2 x 2 image not saved as %1").arg(target);
    return;
  }
  m_results->addItem(tr("2 × 2 image: saved as %1").arg(QDir::toNativeSeparators(target)));
  m_results->show();
  qInfo().noquote() << QStringLiteral("Render all shots: 2 x 2 image saved as %1: %2 x %3, each %4 x %5")
                           .arg(target)
                           .arg(sheet.width())
                           .arg(sheet.height())
                           .arg(cell.width())
                           .arg(cell.height());
}

void RenderImagePanel::showBatchStatus() {
  if (m_workspaceShown || m_batchTotal == 0) {
    return;
  }
  const QString text = tr("Render All Shots: %1 of %2 done").arg(m_batchDone).arg(m_batchTotal);
  m_host.showStatus(text, NoticeLevel::Information);
  qInfo().noquote() << QStringLiteral("Render all shots status: %1 of %2 done").arg(m_batchDone).arg(m_batchTotal);
}

void RenderImagePanel::finishShot(const QString& outcome) {
  if (!m_batchActive) {
    return;
  }
  m_batchActive = false;
  ++m_batchDone;
  m_results->addItem(tr("%1: %2").arg(m_batchItem.name, outcome));
  m_results->show();
  qInfo().noquote() << QStringLiteral("Render all shots: %1 %2").arg(m_batchItem.id, outcome);
  if (!m_queue.isEmpty()) {
    showBatchStatus(); // the last one's with the end
  }
  // The next one once this render's signals are through.
  TestSync::singleShot(0, this, [this] { renderNextShot(); });
}

void RenderImagePanel::showBatch() {
  const int running = m_batchActive ? 1 : 0;
  const int waiting = static_cast<int>(m_queue.size());
  const QString text = running + waiting == 0
                           ? tr("%1 of %2 shots rendered").arg(m_batchDone).arg(m_batchTotal)
                           : tr("%1 running · %2 waiting · %3 done").arg(running).arg(waiting).arg(m_batchDone);
  m_batchCount->setText(text);
  qDebug().noquote() << QStringLiteral("Render all shots: %1 running, %2 waiting, %3 done")
                            .arg(running)
                            .arg(waiting)
                            .arg(m_batchDone);
}

void RenderImagePanel::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  updateFrame();
  m_logged.clear();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void RenderImagePanel::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  updateFrame();
}

void RenderImagePanel::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  const QPoint origin = m_viewer.window()->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](QWidget* widget) {
    const QPoint global = widget->mapToGlobal(widget->rect().center()) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  std::vector<std::pair<const char*, QWidget*>> places = {
      {"field output.width", m_width},         {"field output.height", m_height},
      {"field output.aspect", m_aspect},       {"field output.samples", m_samples},
      {"field output.time_limit", m_timeLimit}, {"field output.denoise", m_denoise},
      {"field output.transparent", m_transparent}, {"field measurements", m_measurements},
      {"field output.format", m_format},
      {"field output.quality", m_quality},     {"camera", m_camera},
      {"size", m_preset},                      {"render", m_render},
      {"cancel", m_cancel},                    {"save", m_save}};
  if (m_inView) {
    places.emplace_back("field folder", m_folder);
  }
  QStringList lines;
  for (const auto& [name, widget] : places) {
    lines << QStringLiteral("Render image %1 at %2").arg(QLatin1String(name), at(widget));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
