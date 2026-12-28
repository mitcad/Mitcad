// SPDX-License-Identifier: MIT
#include "view/TurntableDialog.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <memory>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QEvent>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QSettings>
#include <QShortcut>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QStandardItemModel>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../platform/MacDialogs.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

const QString kGroup = QStringLiteral("turntable/");
// The largest side of a frame: what the video encoders take.
constexpr int kLargest = 8192;

// The frames' size for a size key: the view's, a preset or `custom`.
QSize sizeOf(const QString& key, const QSize& view, const QSize& custom) {
  if (key == QLatin1String("720p")) {
    return QSize(1280, 720);
  }
  if (key == QLatin1String("1080p")) {
    return QSize(1920, 1080);
  }
  if (key == QLatin1String("2160p")) {
    return QSize(3840, 2160);
  }
  if (key == QLatin1String("custom")) {
    return custom;
  }
  return QSize(std::clamp(view.width(), 16, kLargest), std::clamp(view.height(), 16, kLargest));
}

// The file field's text for another output: the video's extension, or the
// frames' folder named after it.
QString pathFor(const QString& path, TurntableOutput output) {
  const QFileInfo file(path.trimmed());
  QString base = file.completeBaseName();
  if (file.suffix().isEmpty() && base.endsWith(QLatin1String("-frames"))) {
    base.chop(7);
  }
  if (base.isEmpty()) {
    base = QStringLiteral("turntable");
  }
  const QString folder = file.path();
  const QString name = turntableHasVideo(output) ? base + QLatin1Char('.') + turntableExtension(output)
                                                 : base + QStringLiteral("-frames");
  return folder.isEmpty() || folder == QLatin1String(".") ? name : QDir(folder).filePath(name);
}

// The frames' folder of a video: beside it, named after it.
QString framesBeside(const QString& video) {
  const QFileInfo file(video);
  return QDir(file.path()).filePath(file.completeBaseName() + QStringLiteral("-frames"));
}

} // namespace

std::optional<TurntableChoice> askTurntable(QWidget* parent, const TurntableDialogInput& input) {
  QSettings store;
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Export Turntable"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  layout->addLayout(form);

  QString ffmpeg = findFfmpeg(store.value(kGroup + QStringLiteral("ffmpeg")).toString());

  auto* output = new QComboBox;
  output->setObjectName(QStringLiteral("turntableOutput"));
  output->addItem(QObject::tr("MP4 video"), turntableOutputKey(TurntableOutput::Mp4));
  output->addItem(QObject::tr("MP4 video and PNG frames"), turntableOutputKey(TurntableOutput::Mp4Frames));
  output->addItem(QObject::tr("WebM video"), turntableOutputKey(TurntableOutput::WebM));
  output->addItem(QObject::tr("WebM video and PNG frames"), turntableOutputKey(TurntableOutput::WebMFrames));
  output->addItem(QObject::tr("PNG frames"), turntableOutputKey(TurntableOutput::Frames));
  form->addRow(QObject::tr("&Save as:"), output);

  auto* file = new QLineEdit;
  file->setObjectName(QStringLiteral("turntablePath"));
  auto* browse = new QPushButton(QObject::tr("Browse…"));
  mac::auxiliaryButton(browse);
  auto* fileRow = new QHBoxLayout;
  fileRow->addWidget(file, 1);
  fileRow->addWidget(browse);
  auto* fileLabel = new QLabel(QObject::tr("&File:"));
  fileLabel->setBuddy(file);
  form->addRow(fileLabel, fileRow);

  auto* ffmpegText = new QLabel;
  ffmpegText->setObjectName(QStringLiteral("turntableFfmpeg"));
  ffmpegText->setWordWrap(true);
  ffmpegText->setTextInteractionFlags(Qt::TextSelectableByMouse);
  auto* locate = new QPushButton(QObject::tr("Locate FFmpeg…"));
  locate->setObjectName(QStringLiteral("turntableLocateFfmpeg"));
  locate->setToolTip(QObject::tr("Chooses the FFmpeg program that encodes the video"));
  mac::auxiliaryButton(locate);
  auto* ffmpegRow = new QHBoxLayout;
  ffmpegRow->addWidget(ffmpegText, 1);
  ffmpegRow->addWidget(locate);
  form->addRow(QObject::tr("Video encoder:"), ffmpegRow);

  // The video's quality (mitcad#5433): High is what the export made before.
  auto* quality = new QComboBox;
  quality->setObjectName(QStringLiteral("turntableQuality"));
  quality->addItem(QObject::tr("Standard"), turntableQualityKey(TurntableQuality::Standard));
  quality->addItem(QObject::tr("High"), turntableQualityKey(TurntableQuality::High));
  quality->addItem(QObject::tr("Maximum"), turntableQualityKey(TurntableQuality::Maximum));
  quality->setToolTip(QObject::tr("Higher quality keeps more detail in a larger video file"));
  form->addRow(QObject::tr("&Quality:"), quality);

  // What the frames animate (mitcad#3840): the camera's turn, or an
  // exploded view's or a motion study's animation, the turn on or off.
  auto* animate = new QComboBox;
  animate->setObjectName(QStringLiteral("turntableAnimate"));
  animate->addItem(QObject::tr("Camera Turn"), turntableAnimateKey(TurntableAnimate::Camera));
  animate->addItem(QObject::tr("Exploded View"), turntableAnimateKey(TurntableAnimate::Explode));
  animate->addItem(QObject::tr("Motion Study"), turntableAnimateKey(TurntableAnimate::Study));
  if (auto* items = qobject_cast<QStandardItemModel*>(animate->model())) {
    if (input.explodeViews.empty()) {
      items->item(1)->setEnabled(false);
      items->item(1)->setToolTip(QObject::tr("The design has no exploded view"));
    }
    if (input.studies.empty()) {
      items->item(2)->setEnabled(false);
      items->item(2)->setToolTip(QObject::tr("The design has no motion study"));
    }
  }
  animate->setToolTip(QObject::tr("What moves in the frames: the camera, or an animation of the design"));
  form->addRow(QObject::tr("An&imate:"), animate);

  auto* content = new QComboBox;
  content->setObjectName(QStringLiteral("turntableContent"));
  auto* contentLabel = new QLabel(QObject::tr("Exploded &view:"));
  contentLabel->setBuddy(content);
  form->addRow(contentLabel, content);

  auto* spanFrom = new QDoubleSpinBox;
  spanFrom->setObjectName(QStringLiteral("turntableFrom"));
  spanFrom->setDecimals(2);
  auto* spanTo = new QDoubleSpinBox;
  spanTo->setObjectName(QStringLiteral("turntableTo"));
  spanTo->setDecimals(2);
  auto* spanRow = new QHBoxLayout;
  spanRow->addWidget(spanFrom);
  spanRow->addWidget(new QLabel(QObject::tr("to")));
  spanRow->addWidget(spanTo);
  spanRow->addStretch(1);
  auto* spanLabel = new QLabel(QObject::tr("Fro&m:"));
  spanLabel->setBuddy(spanFrom);
  form->addRow(spanLabel, spanRow);

  auto* turn = new QCheckBox(QObject::tr("Turn the &camera too"));
  turn->setObjectName(QStringLiteral("turntableTurn"));
  turn->setToolTip(QObject::tr("The camera also turns about the axis while the animation plays"));
  // Off each time the dialog opens: the animation alone unless asked.
  form->addRow(QString(), turn);

  auto* axis = new QComboBox;
  axis->setObjectName(QStringLiteral("turntableAxis"));
  axis->addItem(QObject::tr("Z axis of the design"), QStringLiteral("z"));
  axis->addItem(QObject::tr("Y axis of the design"), QStringLiteral("y"));
  axis->addItem(QObject::tr("X axis of the design"), QStringLiteral("x"));
  axis->addItem(QObject::tr("Up in the view"), QStringLiteral("up"));
  if (!input.selectedAxis.isEmpty()) {
    axis->addItem(QObject::tr("Axis of the selection (%1)").arg(input.selectedAxis), QStringLiteral("selection"));
  }
  axis->setToolTip(QObject::tr("The camera turns about this axis through the middle of the shown bodies"));
  form->addRow(QObject::tr("&Axis:"), axis);

  auto* angle = new QDoubleSpinBox;
  angle->setObjectName(QStringLiteral("turntableAngle"));
  angle->setRange(-3600.0, 3600.0);
  angle->setDecimals(1);
  angle->setSuffix(QObject::tr(" °"));
  angle->setToolTip(QObject::tr("The whole turn; a negative angle turns the other way"));
  form->addRow(QObject::tr("A&ngle:"), angle);

  auto* frames = new QSpinBox;
  frames->setObjectName(QStringLiteral("turntableFrames"));
  frames->setRange(1, kTurntableMaxFrames);
  form->addRow(QObject::tr("F&rames:"), frames);
  auto* fps = new QDoubleSpinBox;
  fps->setObjectName(QStringLiteral("turntableFps"));
  fps->setRange(1.0, kTurntableMaxFps);
  fps->setDecimals(2);
  fps->setSuffix(QObject::tr(" fps"));
  form->addRow(QObject::tr("Frame ra&te:"), fps);
  auto* duration = new QDoubleSpinBox;
  duration->setObjectName(QStringLiteral("turntableDuration"));
  duration->setRange(0.01, kTurntableMaxFrames);
  duration->setDecimals(2);
  duration->setSuffix(QObject::tr(" s"));
  duration->setToolTip(QObject::tr("Sets the frame count for the frame rate"));
  form->addRow(QObject::tr("&Duration:"), duration);
  auto* step = new QLabel;
  step->setObjectName(QStringLiteral("turntableStep"));
  form->addRow(QObject::tr("Between frames:"), step);

  auto* size = new QComboBox;
  size->setObjectName(QStringLiteral("turntableSize"));
  const QSize viewSize = sizeOf(QStringLiteral("view"), input.view, QSize());
  size->addItem(QObject::tr("The view (%1 × %2)").arg(viewSize.width()).arg(viewSize.height()), QStringLiteral("view"));
  size->addItem(QObject::tr("1280 × 720"), QStringLiteral("720p"));
  size->addItem(QObject::tr("1920 × 1080"), QStringLiteral("1080p"));
  size->addItem(QObject::tr("3840 × 2160"), QStringLiteral("2160p"));
  size->addItem(QObject::tr("Custom"), QStringLiteral("custom"));
  form->addRow(QObject::tr("Si&ze:"), size);
  auto* width = new QSpinBox;
  width->setObjectName(QStringLiteral("turntableWidth"));
  width->setRange(16, kLargest);
  width->setSuffix(QObject::tr(" px"));
  auto* height = new QSpinBox;
  height->setObjectName(QStringLiteral("turntableHeight"));
  height->setRange(16, kLargest);
  height->setSuffix(QObject::tr(" px"));
  auto* sizeRow = new QHBoxLayout;
  sizeRow->addWidget(width);
  sizeRow->addWidget(new QLabel(QObject::tr("×")));
  sizeRow->addWidget(height);
  sizeRow->addStretch(1);
  // A row of a layout gets no buddy from the form: its & would show
  // (mitcad#4886).
  auto* sizeLabel = new QLabel(QObject::tr("&Width and height:"));
  sizeLabel->setBuddy(width);
  form->addRow(sizeLabel, sizeRow);

  auto* style = new QComboBox;
  style->setObjectName(QStringLiteral("turntableStyle"));
  style->addItem(QObject::tr("The view's visual style"), QStringLiteral("view"));
  style->addItem(QObject::tr("Rendered"), QStringLiteral("rendered"));
  if (!input.renderer) {
    if (auto* items = qobject_cast<QStandardItemModel*>(style->model())) {
      items->item(1)->setEnabled(false);
      items->item(1)->setToolTip(QObject::tr("No render worker next to MitCad"));
    }
  }
  // In a Rendered view the view's style renders the frames too (mitcad#4886).
  style->setToolTip(QObject::tr("Rendered, or the view's style in a rendered view: rendered as Render Image does"));
  form->addRow(QObject::tr("St&yle:"), style);

  auto* framing = new QComboBox;
  framing->setObjectName(QStringLiteral("turntableFraming"));
  framing->addItem(QObject::tr("The view's camera"), QStringLiteral("view"));
  framing->addItem(QObject::tr("Follow the parts"), QStringLiteral("follow"));
  framing->setToolTip(QObject::tr("Follow the parts keeps the moving parts in the frame"));
  auto* framingLabel = new QLabel(QObject::tr("Framin&g:"));
  framingLabel->setBuddy(framing);
  form->addRow(framingLabel, framing);

  auto* message = new QLabel;
  message->setWordWrap(true);
  setErrorStyleSheet(message);
  layout->addWidget(message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* exportButton = buttons->button(QDialogButtonBox::Ok);
  exportButton->setText(QObject::tr("Export"));
  exportButton->setObjectName(QStringLiteral("turntableExport"));
  // Preview (mitcad#5433): the frames played once in the 3D view.
  QPushButton* previewButton = buttons->addButton(QObject::tr("&Preview"), QDialogButtonBox::ActionRole);
  previewButton->setObjectName(QStringLiteral("turntablePreview"));
  //: %1 a key's name: "…; Esc stops it".
  previewButton->setToolTip(QObject::tr("Plays the frames once in the 3D view in its visual style; %1 stops it")
                                .arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  mac::auxiliaryButton(previewButton);
  previewButton->setVisible(static_cast<bool>(input.preview));
  // Esc stops a playing preview instead of closing the dialog.
  auto* escape = new QShortcut(QKeySequence(Qt::Key_Escape), &dialog);
  escape->setEnabled(false);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);

  // The saved choices.
  const auto pick = [](QComboBox* box, const QString& key, int fallback) {
    const int index = box->findData(key);
    const bool usable = index >= 0 && box->model()->flags(box->model()->index(index, 0)).testFlag(Qt::ItemIsEnabled);
    box->setCurrentIndex(usable ? index : fallback);
  };
  pick(output, store.value(kGroup + QStringLiteral("output"), turntableOutputKey(TurntableOutput::Mp4)).toString(), 0);
  pick(axis, store.value(kGroup + QStringLiteral("axis"), QStringLiteral("z")).toString(), 0);
  pick(size, store.value(kGroup + QStringLiteral("size"), QStringLiteral("view")).toString(), 0);
  pick(style, store.value(kGroup + QStringLiteral("style"), QStringLiteral("view")).toString(), 0);
  angle->setValue(store.value(kGroup + QStringLiteral("angle"), 360.0).toDouble());
  frames->setValue(store.value(kGroup + QStringLiteral("frames"), 72).toInt());
  fps->setValue(store.value(kGroup + QStringLiteral("fps"), 24.0).toDouble());
  width->setValue(store.value(kGroup + QStringLiteral("width"), 1280).toInt());
  height->setValue(store.value(kGroup + QStringLiteral("height"), 720).toInt());
  pick(animate, store.value(kGroup + QStringLiteral("animate"), turntableAnimateKey(TurntableAnimate::Camera)).toString(),
       0);
  pick(framing, store.value(kGroup + QStringLiteral("framing"), QStringLiteral("view")).toString(), 0);
  pick(quality, store.value(kGroup + QStringLiteral("quality"), turntableQualityKey(TurntableQuality::High)).toString(),
       1);

  const auto chosenAnimate = [animate] {
    return turntableAnimateOf(animate->currentData().toString()).value_or(TurntableAnimate::Camera);
  };
  // The views or studies of the kind chosen, and the span of the one chosen.
  const auto contentItems = [&input, chosenAnimate] {
    return chosenAnimate() == TurntableAnimate::Study ? input.studies : input.explodeViews;
  };
  const auto contentSpan = [content, contentItems] {
    for (const TurntableContentItem& item : contentItems()) {
      if (item.name == content->currentData().toString()) {
        return item.span;
      }
    }
    return 0.0;
  };
  // The frames for the span: an exploded view's seconds at the frame rate,
  // a study's steps one a frame.
  const auto spanFrames = [chosenAnimate, spanFrom, spanTo, fps, frames] {
    const int count = chosenAnimate() == TurntableAnimate::Study
                          ? turntableStudyFrames(spanFrom->value(), spanTo->value())
                          : turntableSpanFrames(spanTo->value() - spanFrom->value(), fps->value());
    frames->setValue(count);
  };
  // The span of the view or study chosen: from its start to its end.
  const auto fillSpan = [chosenAnimate, contentSpan, spanFrom, spanTo, spanFrames] {
    const bool study = chosenAnimate() == TurntableAnimate::Study;
    const double span = contentSpan();
    for (QDoubleSpinBox* box : {spanFrom, spanTo}) {
      const QSignalBlocker block(box);
      if (study) {
        box->setRange(-100000.0, 100000.0);
        box->setSuffix(QString());
      } else {
        box->setRange(0.0, std::max(span, 0.01));
        box->setSuffix(QObject::tr(" s"));
      }
    }
    {
      const QSignalBlocker blockFrom(spanFrom);
      const QSignalBlocker blockTo(spanTo);
      spanFrom->setValue(0.0);
      spanTo->setValue(span);
    }
    spanFrames();
  };
  // The views or studies of the kind chosen in the list.
  const auto fillContent = [&input, content, contentLabel, chosenAnimate, contentItems, fillSpan] {
    const TurntableAnimate kind = chosenAnimate();
    {
      const QSignalBlocker block(content);
      content->clear();
      for (const TurntableContentItem& item : contentItems()) {
        content->addItem(item.name, item.name);
      }
      const int shown = kind == TurntableAnimate::Explode ? content->findData(input.shownExplode) : -1;
      content->setCurrentIndex(shown >= 0 ? shown : 0);
    }
    contentLabel->setText(kind == TurntableAnimate::Study ? QObject::tr("Motion st&udy:")
                                                          : QObject::tr("Exploded &view:"));
    if (kind != TurntableAnimate::Camera) {
      fillSpan();
    }
  };
  fillContent();

  const auto chosenOutput = [output] {
    return turntableOutputOf(output->currentData().toString()).value_or(TurntableOutput::Mp4);
  };
  // The video outputs need the FFmpeg program.
  const auto showFfmpeg = [&ffmpeg, output, ffmpegText, pick] {
    if (auto* items = qobject_cast<QStandardItemModel*>(output->model())) {
      for (int row = 0; row < items->rowCount(); ++row) {
        const auto kind = turntableOutputOf(items->item(row)->data(Qt::UserRole).toString());
        if (kind && turntableHasVideo(*kind)) {
          items->item(row)->setEnabled(!ffmpeg.isEmpty());
          items->item(row)->setToolTip(ffmpeg.isEmpty() ? QObject::tr("Needs the FFmpeg program") : QString());
        }
      }
    }
    if (!output->model()->flags(output->model()->index(output->currentIndex(), 0)).testFlag(Qt::ItemIsEnabled)) {
      pick(output, turntableOutputKey(TurntableOutput::Frames), output->count() - 1);
    }
    ffmpegText->setText(ffmpeg.isEmpty()
                            ? QObject::tr("No FFmpeg program found: install FFmpeg for video, or save PNG frames.")
                            : QObject::tr("FFmpeg, %1").arg(QDir::toNativeSeparators(ffmpeg)));
  };
  showFfmpeg();
  file->setText(pathFor(input.start, chosenOutput()));

  // The turn and the played time between frames.
  const auto showStep = [=] {
    const TurntableAnimate played = chosenAnimate();
    const bool turning = played == TurntableAnimate::Camera || turn->isChecked();
    const QString turnStep = QString::number(turntableStep(angle->value(), frames->value()), 'f', 2);
    const QString timeStep =
        QString::number(turntableContentTime(spanFrom->value(), spanTo->value(), 1, frames->value()) - spanFrom->value(),
                        'f', played == TurntableAnimate::Study ? 2 : 3);
    if (played == TurntableAnimate::Camera) {
      step->setText(QObject::tr("%1°").arg(turnStep));
    } else if (played == TurntableAnimate::Study) {
      step->setText(turning ? QObject::tr("%1°, study step +%2").arg(turnStep, timeStep)
                            : QObject::tr("Study step +%1").arg(timeStep));
    } else {
      step->setText(turning ? QObject::tr("%1°, %2 s").arg(turnStep, timeStep) : QObject::tr("%1 s").arg(timeStep));
    }
  };
  const auto follow = [=] {
    const TurntableOutput kind = chosenOutput();
    fileLabel->setText(turntableHasVideo(kind) ? QObject::tr("&File:") : QObject::tr("&Folder:"));
    quality->setEnabled(turntableHasVideo(kind));
    quality->setToolTip(turntableHasVideo(kind)
                            ? QObject::tr("Higher quality keeps more detail in a larger video file")
                            : QObject::tr("Only a video has a quality: PNG frames keep every pixel"));
    const bool custom = size->currentData().toString() == QLatin1String("custom");
    width->setEnabled(custom);
    height->setEnabled(custom);
    {
      const QSignalBlocker block(duration);
      duration->setValue(frames->value() / fps->value());
    }
    // An exploded view's or a study's rows; the axis and the angle while
    // the camera turns (mitcad#3840).
    const bool played = chosenAnimate() != TurntableAnimate::Camera;
    form->setRowVisible(content, played);
    form->setRowVisible(spanRow, played);
    form->setRowVisible(turn, played);
    form->setRowVisible(framing, played);
    const bool turning = !played || turn->isChecked();
    axis->setEnabled(turning);
    angle->setEnabled(turning);
    showStep();
  };
  follow();
  QObject::connect(output, &QComboBox::currentIndexChanged, &dialog, [=] {
    file->setText(pathFor(file->text(), chosenOutput()));
    follow();
    qDebug().noquote() << QStringLiteral("Turntable dialog: output = %1").arg(output->currentData().toString());
  });
  QObject::connect(size, &QComboBox::currentIndexChanged, &dialog, [=] {
    follow();
    qDebug().noquote() << QStringLiteral("Turntable dialog: size = %1").arg(size->currentData().toString());
  });
  QObject::connect(axis, &QComboBox::currentIndexChanged, &dialog, [axis] {
    qDebug().noquote() << QStringLiteral("Turntable dialog: axis = %1").arg(axis->currentData().toString());
  });
  QObject::connect(style, &QComboBox::currentIndexChanged, &dialog, [style] {
    qDebug().noquote() << QStringLiteral("Turntable dialog: style = %1").arg(style->currentData().toString());
  });
  QObject::connect(frames, &QSpinBox::valueChanged, &dialog, [follow] { follow(); });
  QObject::connect(fps, &QDoubleSpinBox::valueChanged, &dialog, [=](double rate) {
    // An exploded view keeps its duration at another rate (mitcad#3840).
    if (chosenAnimate() == TurntableAnimate::Explode) {
      const QSignalBlocker block(frames);
      frames->setValue(std::clamp(static_cast<int>(std::lround(duration->value() * rate)), 1, kTurntableMaxFrames));
    }
    follow();
  });
  QObject::connect(angle, &QDoubleSpinBox::valueChanged, &dialog, [follow] { follow(); });
  QObject::connect(duration, &QDoubleSpinBox::valueChanged, &dialog, [=](double seconds) {
    const QSignalBlocker block(frames);
    frames->setValue(std::clamp(static_cast<int>(std::lround(seconds * fps->value())), 1, kTurntableMaxFrames));
    showStep();
  });
  // An exploded view or a study (mitcad#3840): its list, its span and the
  // frames the span takes.
  QObject::connect(animate, &QComboBox::currentIndexChanged, &dialog, [=] {
    fillContent();
    follow();
    qDebug().noquote() << QStringLiteral("Turntable dialog: animate = %1").arg(animate->currentData().toString());
  });
  QObject::connect(content, &QComboBox::currentIndexChanged, &dialog, [=] {
    fillSpan();
    follow();
    qDebug().noquote() << QStringLiteral("Turntable dialog: content = %1, span %2")
                              .arg(content->currentData().toString())
                              .arg(contentSpan());
  });
  QObject::connect(spanFrom, &QDoubleSpinBox::valueChanged, &dialog, [=] {
    spanFrames();
    follow();
  });
  QObject::connect(spanTo, &QDoubleSpinBox::valueChanged, &dialog, [=] {
    spanFrames();
    follow();
  });
  QObject::connect(turn, &QCheckBox::toggled, &dialog, [=](bool on) {
    follow();
    qDebug().noquote() << QStringLiteral("Turntable dialog: turn = %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  QObject::connect(framing, &QComboBox::currentIndexChanged, &dialog, [framing] {
    qDebug().noquote() << QStringLiteral("Turntable dialog: framing = %1").arg(framing->currentData().toString());
  });
  QObject::connect(quality, &QComboBox::currentIndexChanged, &dialog, [quality] {
    qDebug().noquote() << QStringLiteral("Turntable dialog: quality = %1").arg(quality->currentData().toString());
  });

  // The choice the fields make, without its files, and what keeps it from
  // playing, in words (empty: nothing): the export's and the Preview's.
  const auto collect = [&input, &ffmpeg, chosenOutput, chosenAnimate, axis, angle, frames, fps, size, width, height,
                        style, turn, content, spanFrom, spanTo, framing, quality](TurntableChoice& choice) {
    choice.output = chosenOutput();
    choice.axis = axis->currentData().toString();
    choice.angle = angle->value();
    choice.frames = frames->value();
    choice.fps = fps->value();
    choice.sizeKey = size->currentData().toString();
    choice.size = turntableFrameSize(sizeOf(choice.sizeKey, input.view, QSize(width->value(), height->value())),
                                     choice.output);
    choice.rendered = style->currentData().toString() == QLatin1String("rendered");
    choice.ffmpeg = ffmpeg;
    choice.quality = turntableQualityOf(quality->currentData().toString()).value_or(TurntableQuality::High);
    choice.animate = chosenAnimate();
    choice.turn = choice.animate == TurntableAnimate::Camera || turn->isChecked();
    if (choice.animate != TurntableAnimate::Camera) {
      choice.content = content->currentData().toString();
      choice.from = spanFrom->value();
      choice.to = spanTo->value();
      choice.followParts = framing->currentData().toString() == QLatin1String("follow");
      if (choice.content.isEmpty()) {
        return choice.animate == TurntableAnimate::Study ? QObject::tr("Choose the motion study to play.")
                                                         : QObject::tr("Choose the exploded view to play.");
      }
      if (choice.from == choice.to) {
        return QObject::tr("Give a span to play: From and to are the same.");
      }
      if (!choice.turn) {
        choice.angle = 0.0;
      }
    }
    if (choice.turn && choice.angle == 0.0) {
      return choice.animate == TurntableAnimate::Camera
                 ? QObject::tr("Give an angle to turn.")
                 : QObject::tr("Give an angle to turn, or clear Turn the camera too.");
    }
    return QString();
  };

  // The Preview playing (mitcad#5433): the function that stops it, empty
  // while none plays; shared, as its end may come after the dialog.
  auto playing = std::make_shared<TurntablePreviewStop>();
  const auto stopPreview = [playing](const QString& why) {
    if (*playing) {
      const TurntablePreviewStop stop = *playing; // the end clears *playing
      stop(why);
    }
  };
  const QPointer<QPushButton> previewGuard(previewButton);
  const QPointer<QShortcut> escapeGuard(escape);
  const QPointer<QLabel> messageGuard(message);
  QObject::connect(previewButton, &QPushButton::clicked, &dialog, [&input, collect, playing, stopPreview, message,
                                                                   previewButton, escape, previewGuard, escapeGuard,
                                                                   messageGuard] {
    if (*playing) {
      stopPreview(QStringLiteral("Stop Preview"));
      return;
    }
    TurntableChoice choice;
    const QString problem = collect(choice);
    if (!problem.isEmpty()) {
      message->setText(problem);
      return;
    }
    message->clear();
    previewButton->setText(QObject::tr("Stop &Preview"));
    escape->setEnabled(true);
    qDebug().noquote() << QStringLiteral("Turntable dialog: preview, %1 frames of %2 deg about %3 at %4 fps, %5")
                              .arg(choice.frames)
                              .arg(choice.angle)
                              .arg(choice.axis)
                              .arg(choice.fps)
                              .arg(turntableAnimateKey(choice.animate));
    // Whether it ended before the call gave back its stop (it could not start).
    auto ended = std::make_shared<bool>(false);
    TurntablePreviewStop stop =
        input.preview(choice, [playing, ended, previewGuard, escapeGuard, messageGuard](const QString& why) {
          *ended = true;
          *playing = nullptr;
          if (previewGuard) {
            previewGuard->setText(QObject::tr("&Preview"));
          }
          if (escapeGuard) {
            escapeGuard->setEnabled(false);
          }
          if (messageGuard && !why.isEmpty()) {
            messageGuard->setText(why);
          }
          qDebug().noquote() << QStringLiteral("Turntable dialog: preview ended%1")
                                    .arg(why.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(why));
        });
    if (!*ended) {
      *playing = std::move(stop);
    }
  });
  QObject::connect(escape, &QShortcut::activated, &dialog, [stopPreview] { stopPreview(QStringLiteral("Esc")); });
  QObject::connect(browse, &QPushButton::clicked, &dialog, [&dialog, file, chosenOutput] {
    const TurntableOutput kind = chosenOutput();
    QString picked;
    if (turntableHasVideo(kind)) {
      const QString filter = turntableExtension(kind) == QLatin1String("webm") ? QObject::tr("WebM video (*.webm)")
                                                                              : QObject::tr("MP4 video (*.mp4)");
      picked = dialogSaveFileName(&dialog, QObject::tr("Export Turntable"), file->text(), filter);
    } else {
      picked = dialogDirectory(&dialog, QObject::tr("Export Turntable"), QFileInfo(file->text()).path());
    }
    if (!picked.isEmpty()) {
      file->setText(turntableHasVideo(kind) ? pathFor(picked, kind) : picked);
    }
  });
  QObject::connect(locate, &QPushButton::clicked, &dialog, [&dialog, &ffmpeg, &store, showFfmpeg] {
    const QString picked = dialogOpenFileName(&dialog, QObject::tr("Locate FFmpeg"), QFileInfo(ffmpeg).path());
    if (picked.isEmpty()) {
      return;
    }
    const QString found = findFfmpeg(picked);
    if (found != QFileInfo(picked).absoluteFilePath()) {
      sheetWarning(&dialog, QObject::tr("Locate FFmpeg"),
                   QObject::tr("%1 is not a program.").arg(QDir::toNativeSeparators(picked)));
      return;
    }
    ffmpeg = found;
    store.setValue(kGroup + QStringLiteral("ffmpeg"), ffmpeg);
    qDebug().noquote() << QStringLiteral("Turntable dialog: FFmpeg = %1").arg(ffmpeg);
    showFfmpeg();
  });

  file->setFocus();
  file->selectAll();
  dialog.resize(560, dialog.sizeHint().height());
  qDebug().noquote() << QStringLiteral("Turntable dialog opened: %1, axis %2, %3 deg, %4 frames at %5 fps, size %6, "
                                       "style %7, FFmpeg %8")
                            .arg(output->currentData().toString(), axis->currentData().toString())
                            .arg(angle->value())
                            .arg(frames->value())
                            .arg(fps->value())
                            .arg(size->currentData().toString(), style->currentData().toString(),
                                 ffmpeg.isEmpty() ? QStringLiteral("none") : ffmpeg);
  // The file or folder proposed (mitcad#4886: beside the last one).
  qDebug().noquote() << QStringLiteral("Turntable dialog file: %1").arg(logname::file(file->text()));
  // Where the inputs are, in the dialog's own coordinates.
  qDebug().noquote() << QStringLiteral("Turntable dialog animate: %1, %2 exploded view(s), %3 motion stud(ies)")
                            .arg(animate->currentData().toString())
                            .arg(input.explodeViews.size())
                            .arg(input.studies.size());
  TestSync::singleShot(200, &dialog, [&dialog, output, file, axis, angle, frames, fps, size, style, buttons, animate,
                                      content, framing, quality, previewButton] {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    const auto at = [&dialog](const QWidget* widget) {
      const QPoint p = widget->mapTo(&dialog, widget->rect().center());
      return QStringLiteral("%1,%2").arg(p.x()).arg(p.y());
    };
    const std::pair<const char*, QWidget*> places[] = {{"output", output}, {"file", file},   {"axis", axis},
                                                       {"angle", angle},   {"frames", frames}, {"fps", fps},
                                                       {"size", size},     {"style", style},
                                                       {"animate", animate}, {"content", content},
                                                       {"framing", framing}, {"quality", quality}};
    for (const auto& [name, widget] : places) {
      qDebug().noquote() << QStringLiteral("Turntable dialog %1 at %2").arg(QLatin1String(name), at(widget));
    }
    if (QPushButton* ok = buttons->button(QDialogButtonBox::Ok)) {
      qDebug().noquote() << QStringLiteral("Turntable dialog Export at %1").arg(at(ok));
    }
    if (previewButton->isVisible()) {
      qDebug().noquote() << QStringLiteral("Turntable dialog Preview at %1").arg(at(previewButton));
    }
  });

  prepareModal(&dialog);
  for (;;) {
    const int result = execDialog(&dialog);
    // A preview playing stops as the dialog closes: the camera and the
    // design are as they were before an export starts (mitcad#5433).
    stopPreview(QStringLiteral("the dialog closed"));
    if (result != QDialog::Accepted) {
      break;
    }
    TurntableChoice choice;
    const QString problem = collect(choice);
    const QString path = file->text().trimmed();
    if (path.isEmpty()) {
      message->setText(turntableHasVideo(choice.output) ? QObject::tr("Give the video file to write.")
                                                        : QObject::tr("Give the folder for the frames."));
      continue;
    }
    if (!problem.isEmpty()) {
      message->setText(problem);
      continue;
    }
    if (turntableHasVideo(choice.output)) {
      if (ffmpeg.isEmpty()) {
        message->setText(QObject::tr("A video needs the FFmpeg program: install FFmpeg or locate it."));
        continue;
      }
      choice.video = QFileInfo(pathFor(path, choice.output)).absoluteFilePath();
      if (turntableKeepsFrames(choice.output)) {
        choice.framesFolder = framesBeside(choice.video);
      }
    } else {
      choice.framesFolder = QFileInfo(path).absoluteFilePath();
    }
    if (!choice.video.isEmpty() && QFileInfo::exists(choice.video) &&
        sheetQuestion(&dialog, QObject::tr("Export Turntable"),
                      QObject::tr("%1 exists. Replace it?").arg(QFileInfo(choice.video).fileName())) !=
            QMessageBox::Yes) {
      continue;
    }
    if (!choice.framesFolder.isEmpty() &&
        !QDir(choice.framesFolder).entryList({QStringLiteral("frame-*.png")}, QDir::Files).isEmpty() &&
        sheetQuestion(&dialog, QObject::tr("Export Turntable"),
                      QObject::tr("%1 has frames. Replace them?").arg(QDir::toNativeSeparators(choice.framesFolder))) !=
            QMessageBox::Yes) {
      continue;
    }
    store.setValue(kGroup + QStringLiteral("output"), turntableOutputKey(choice.output));
    store.setValue(kGroup + QStringLiteral("axis"), choice.axis);
    store.setValue(kGroup + QStringLiteral("angle"), angle->value()); // also while the camera stays still
    store.setValue(kGroup + QStringLiteral("frames"), choice.frames);
    store.setValue(kGroup + QStringLiteral("fps"), choice.fps);
    store.setValue(kGroup + QStringLiteral("size"), choice.sizeKey);
    store.setValue(kGroup + QStringLiteral("width"), width->value());
    store.setValue(kGroup + QStringLiteral("height"), height->value());
    store.setValue(kGroup + QStringLiteral("style"), choice.rendered ? QStringLiteral("rendered") : QStringLiteral("view"));
    store.setValue(kGroup + QStringLiteral("animate"), turntableAnimateKey(choice.animate));
    store.setValue(kGroup + QStringLiteral("framing"), framing->currentData().toString());
    store.setValue(kGroup + QStringLiteral("quality"), quality->currentData().toString());
    if (turntableHasVideo(choice.output)) {
      qDebug().noquote() << QStringLiteral("Turntable dialog: video quality %1").arg(turntableQualityKey(choice.quality));
    }
    qDebug().noquote() << QStringLiteral("Turntable dialog: %1, %2 frames of %3 deg about %4 at %5 fps, %6 x %7, %8, "
                                         "video %9, frames %10")
                              .arg(turntableOutputKey(choice.output))
                              .arg(choice.frames)
                              .arg(choice.angle)
                              .arg(choice.axis)
                              .arg(choice.fps)
                              .arg(choice.size.width())
                              .arg(choice.size.height())
                              .arg(choice.rendered ? QStringLiteral("rendered") : QStringLiteral("view style"),
                                   choice.video.isEmpty() ? QStringLiteral("none") : choice.video,
                                   choice.framesFolder.isEmpty() ? QStringLiteral("none") : choice.framesFolder);
    if (choice.animate != TurntableAnimate::Camera) {
      qDebug().noquote() << QStringLiteral("Turntable dialog: animate %1 %2 from %3 to %4, camera turn %5, framing %6")
                                .arg(turntableAnimateKey(choice.animate), choice.content)
                                .arg(choice.from)
                                .arg(choice.to)
                                .arg(choice.turn ? QStringLiteral("on") : QStringLiteral("off"),
                                     choice.followParts ? QStringLiteral("follow the parts") : QStringLiteral("view"));
    }
    return choice;
  }
  return std::nullopt;
}

} // namespace mitcad
