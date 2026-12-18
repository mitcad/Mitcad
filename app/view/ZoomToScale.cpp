// SPDX-License-Identifier: MIT
// View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691;
// app/COMMANDS.md "Zoom to Scale"): a small dialog with the scale (1:1 by
// default, any ratio the Drawing workspace's scale field takes) and the
// screen's density with where it comes from, calibrated or the system's;
// OK zooms the window's view so that one length unit of the design spans
// the scale times that length on the physical screen
// (OcctViewer::zoomToVisibleHeight, about the middle of the free area). And
// the Screen Calibration dialog (editScreenCalibration).

#include "ZoomToScale.hpp"

#include <algorithm>
#include <cmath>

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QLabel>
#include <QLocale>
#include <QPaintEvent>
#include <QPainter>
#include <QPushButton>
#include <QScreen>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../browser/DocumentHost.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Numbers.hpp"
#include "ViewController.hpp"

namespace mitcad {

namespace {

// The line the calibration draws: `devicePixels` long on the screen,
// with a tick at each end, in the window's text color.
class CalibrationLine : public QWidget {
public:
  explicit CalibrationLine(double devicePixels, QWidget* parent = nullptr)
      : QWidget(parent), m_devicePixels(devicePixels) {
    setObjectName(QStringLiteral("screenCalibrationLine"));
    setMinimumSize(sizeHint());
  }

  QSize sizeHint() const override {
    return {static_cast<int>(std::ceil(logicalLength())) + 2 * kMargin, kHeight};
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QPen pen(palette().color(QPalette::WindowText));
    pen.setCosmetic(true);
    pen.setWidthF(0.0); // one device pixel
    painter.setPen(pen);
    const double left = kMargin;
    const double right = kMargin + logicalLength();
    const double middle = height() / 2.0;
    painter.drawLine(QPointF(left, middle), QPointF(right, middle));
    painter.drawLine(QPointF(left, middle - kTick), QPointF(left, middle + kTick));
    painter.drawLine(QPointF(right, middle - kTick), QPointF(right, middle + kTick));
  }

private:
  static constexpr int kMargin = 16;
  static constexpr int kHeight = 40;
  static constexpr double kTick = 10.0;

  double logicalLength() const {
    const double ratio = devicePixelRatioF() > 0.0 ? devicePixelRatioF() : 1.0;
    return m_devicePixels / ratio;
  }

  double m_devicePixels;
};

QString densityText(const ScreenDensity& density) {
  const QString number = QLocale().toString(density.pixelsPerMm, 'f', 2);
  return density.calibrated ? ViewController::tr("%1 pixels per mm, calibrated").arg(number)
                            : ViewController::tr("%1 pixels per mm, from the system").arg(number);
}

} // namespace

ViewScreen viewScreen(const QWidget* widget) {
  ViewScreen out;
  const QScreen* screen = widget != nullptr ? widget->screen() : nullptr;
  if (screen == nullptr) {
    screen = QGuiApplication::primaryScreen();
  }
  out.devicePixelRatio = widget != nullptr ? widget->devicePixelRatioF() : 1.0;
  if (screen == nullptr) {
    out.systemPixelsPerMm = systemPixelsPerMm(0.0, out.devicePixelRatio);
    return out;
  }
  out.key = screenKey(screen->name(), screen->geometry());
  out.systemPixelsPerMm = systemPixelsPerMm(screen->physicalDotsPerInch(), out.devicePixelRatio);
  return out;
}

bool editScreenCalibration(QWidget* parent, const ViewScreen& screen, ScreenCalibrations& calibrations) {
  const ScreenDensity now = screenDensity(calibrations, screen.key, screen.systemPixelsPerMm);
  // The nominal 100 mm at the density used now, whole device pixels.
  const double drawnPixels = std::max(1.0, std::round(kCalibrationLineMm * now.pixelsPerMm));
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("screenCalibrationDialog"));
  dialog.setWindowTitle(ViewController::tr("Screen Calibration"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* note = new QLabel(ViewController::tr("Hold a ruler to the screen, measure the line below from one tick to "
                                             "the other and type its length. Zoom to Scale then shows true sizes "
                                             "on this screen."));
  note->setWordWrap(true);
  layout->addWidget(note);
  layout->addWidget(new CalibrationLine(drawnPixels), 0, Qt::AlignHCenter);
  auto* form = new QFormLayout;
  auto* measured = new DecimalSpinBox;
  measured->setObjectName(QStringLiteral("screenCalibrationMeasured"));
  measured->setDecimals(1);
  measured->setRange(kLeastMeasuredMm, kMostMeasuredMm);
  measured->setSingleStep(1.0);
  measured->setSuffix(ViewController::tr(" mm"));
  measured->setValue(kCalibrationLineMm);
  measured->setToolTip(ViewController::tr("The line's length as the ruler shows it"));
  auto* measuredLabel = new QLabel(ViewController::tr("&Measured length:"));
  measuredLabel->setBuddy(measured);
  form->addRow(measuredLabel, measured);
  auto* current = new QLabel(densityText(now));
  current->setObjectName(QStringLiteral("screenCalibrationNow"));
  form->addRow(ViewController::tr("Now:"), current);
  layout->addLayout(form);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  auto* clear = buttons->addButton(ViewController::tr("Clear Calibration"), QDialogButtonBox::ResetRole);
  clear->setObjectName(QStringLiteral("screenCalibrationClear"));
  clear->setAutoDefault(false);
  clear->setEnabled(now.calibrated);
  clear->setToolTip(ViewController::tr("Use the size the system reports for this screen again"));
  bool cleared = false;
  QObject::connect(clear, &QPushButton::clicked, &dialog, [&dialog, &cleared] {
    cleared = true;
    dialog.accept();
  });
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  qDebug().noquote() << QStringLiteral("Screen calibration dialog opened %1: %2 px/mm (%3), line %4 px")
                            .arg(screen.key)
                            .arg(now.pixelsPerMm, 0, 'f', 4)
                            .arg(now.source())
                            .arg(drawnPixels, 0, 'f', 0);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Screen calibration dialog cancelled");
    return false;
  }
  if (cleared) {
    calibrations.clear(screen.key);
    qDebug().noquote() << QStringLiteral("Screen calibration %1: cleared, %2 px/mm from the system")
                              .arg(screen.key)
                              .arg(screen.systemPixelsPerMm, 0, 'f', 4);
    return true;
  }
  const std::optional<double> density = calibratedPixelsPerMm(drawnPixels, measured->value());
  if (!density) {
    // The field's range keeps the length in what a density takes.
    qDebug().noquote() << QStringLiteral("Screen calibration %1: refused, %2 mm measured for %3 px")
                              .arg(screen.key)
                              .arg(measured->value(), 0, 'f', 1)
                              .arg(drawnPixels, 0, 'f', 0);
    return false;
  }
  calibrations.set(screen.key, *density);
  qDebug().noquote() << QStringLiteral("Screen calibration %1: %2 px/mm").arg(screen.key).arg(*density, 0, 'f', 4);
  return true;
}

void ViewController::showZoomToScale() {
  QDialog dialog(m_window);
  dialog.setObjectName(QStringLiteral("zoomToScaleDialog"));
  dialog.setWindowTitle(tr("Zoom to Scale"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* note = new QLabel(tr("Shows the design at this scale on the screen: at 1:1 a length in the design "
                             "measures the same with a ruler held to the screen."));
  note->setWordWrap(true);
  layout->addWidget(note);
  auto* form = new QFormLayout;
  // The Drawing workspace's ratios (mitcad#1169): a choice or any typed.
  auto* scale = new QComboBox;
  scale->setObjectName(QStringLiteral("zoomScale"));
  scale->setEditable(true);
  scale->setInsertPolicy(QComboBox::NoInsert);
  for (const char* ratio : {"10:1", "5:1", "2:1", "1:1", "1:2", "1:5", "1:10"}) {
    scale->addItem(QString::fromLatin1(ratio));
  }
  scale->setCurrentText(m_zoomScale);
  scale->setToolTip(tr("Screen length to design length, such as 1:1, 2:1 or 1:2.5"));
  auto* scaleLabel = new QLabel(tr("&Scale:"));
  scaleLabel->setBuddy(scale);
  form->addRow(scaleLabel, scale);
  auto* density = new QLabel;
  density->setObjectName(QStringLiteral("zoomScaleDensity"));
  auto* calibrate = new QPushButton(tr("Calibrate Screen…"));
  calibrate->setObjectName(QStringLiteral("zoomScaleCalibrate"));
  calibrate->setAutoDefault(false);
  calibrate->setToolTip(tr("Measure a line on this screen with a ruler so that the scale is true"));
  auto* screenRow = new QHBoxLayout;
  screenRow->addWidget(density, 1);
  screenRow->addWidget(calibrate);
  form->addRow(tr("Screen:"), screenRow);
  layout->addLayout(form);
  auto* problem = new QLabel(tr("Type the scale as two numbers with a colon between them, such as 1:1, 2:1 "
                                "or 1:2.5."));
  problem->setObjectName(QStringLiteral("zoomScaleProblem"));
  problem->setWordWrap(true);
  problem->hide();
  layout->addWidget(problem);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  // The density of the screen the view is on, as OK will use it.
  const auto showDensity = [this, density] {
    const ViewScreen screen = viewScreen(&m_viewer);
    const ScreenDensity used = screenDensity(savedScreenCalibrations(), screen.key, screen.systemPixelsPerMm);
    density->setText(densityText(used));
    return used;
  };
  const auto checkScale = [problem, ok](const QString& text) {
    const bool valid = zoomScale(text).has_value();
    problem->setVisible(!valid);
    if (ok != nullptr) {
      ok->setEnabled(valid);
    }
  };
  connect(scale, &QComboBox::editTextChanged, &dialog, checkScale);
  checkScale(scale->currentText());
  connect(calibrate, &QPushButton::clicked, &dialog, [this, &dialog, showDensity] {
    const ViewScreen screen = viewScreen(&m_viewer);
    ScreenCalibrations calibrations = savedScreenCalibrations();
    if (!editScreenCalibration(&dialog, screen, calibrations)) {
      return;
    }
    saveScreenCalibrations(calibrations);
    showDensity();
  });
  const ScreenDensity opened = showDensity();
  qDebug().noquote() << QStringLiteral("Zoom to scale dialog opened: %1, %2 px/mm (%3) on %4")
                            .arg(scale->currentText())
                            .arg(opened.pixelsPerMm, 0, 'f', 4)
                            .arg(opened.source(), viewScreen(&m_viewer).key);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Zoom to scale dialog cancelled");
    return;
  }
  const std::optional<ZoomScale> chosen = zoomScale(scale->currentText());
  if (!chosen) {
    return; // OK is not offered for it
  }
  // The screen the view is on now: a window moved to another screen uses
  // that screen's calibration.
  const ViewScreen screen = viewScreen(&m_viewer);
  const ScreenDensity used = screenDensity(savedScreenCalibrations(), screen.key, screen.systemPixelsPerMm);
  const QSize pixels = m_viewer.viewPixelSize();
  const std::optional<double> height = scaledViewHeight(pixels.height(), used.pixelsPerMm, chosen->ratio);
  if (!height || !m_viewer.zoomToVisibleHeight(*height)) {
    qDebug().noquote() << QStringLiteral("Zoom to scale %1: refused, the view is %2 x %3 px")
                              .arg(chosen->text)
                              .arg(pixels.width())
                              .arg(pixels.height());
    m_host.showStatus(tr("Could not zoom to the scale: the view is not shown yet."), NoticeLevel::Warning);
    return;
  }
  m_zoomScale = chosen->text;
  const QSizeF shown = m_viewer.visibleSize();
  qDebug().noquote() << QStringLiteral("Zoom to scale %1: %2 px/mm (%3), view %4 x %5 mm, %6 x %7 px on %8")
                            .arg(chosen->text)
                            .arg(used.pixelsPerMm, 0, 'f', 4)
                            .arg(used.source())
                            .arg(shown.width(), 0, 'f', 2)
                            .arg(shown.height(), 0, 'f', 2)
                            .arg(pixels.width())
                            .arg(pixels.height())
                            .arg(screen.key);
}

} // namespace mitcad
