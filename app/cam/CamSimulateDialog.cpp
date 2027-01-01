// SPDX-License-Identifier: MIT
// Simulate's window (mitcad#1013; CamSimulateDialog.hpp).
#include "CamSimulateDialog.hpp"

#include <algorithm>
#include <cmath>

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHideEvent>
#include <QLabel>
#include <QPushButton>
#include <QSlider>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "CamFeedColor.hpp"
#include "CamToolpaths.hpp"

namespace mitcad {
namespace {

// Play's step: one every 30 ms; at 1× about 20 seconds from start to end
// (cam::playbackAdvance).
constexpr int kStepMs = 30;

QLabel* readout(const char* name) {
  auto* label = new QLabel;
  label->setObjectName(QString::fromLatin1(name));
  label->setTextFormat(Qt::PlainText);
  label->setTextInteractionFlags(Qt::TextSelectableByMouse);
  return label;
}

QCheckBox* shown(const QString& text, const char* name, const QString& tip) {
  auto* box = new QCheckBox(text);
  box->setObjectName(QString::fromLatin1(name));
  box->setToolTip(tip);
  box->setChecked(true);
  return box;
}

QString onOff(const QCheckBox* box) {
  return box->isChecked() ? QStringLiteral("on") : QStringLiteral("off");
}

} // namespace

CamSimulateDialog::CamSimulateDialog(QWidget* parent) : QDialog(parent) {
  setObjectName(QStringLiteral("camSimulateDialog"));
  setWindowTitle(tr("Simulate"));
  auto* layout = new QVBoxLayout(this);
  m_label = new QLabel;
  m_label->setObjectName(QStringLiteral("camSimulatePlace"));
  m_label->setTextFormat(Qt::PlainText);
  m_label->setWordWrap(true);
  layout->addWidget(m_label);
  auto* row = new QHBoxLayout;
  m_play = new QPushButton(tr("Play"));
  m_play->setObjectName(QStringLiteral("camSimulatePlay"));
  m_play->setToolTip(tr("Moves the tool along the toolpaths, or stops it"));
  m_play->setAutoDefault(false);
  row->addWidget(m_play);
  m_next = new QPushButton(tr("Next Move"));
  m_next->setObjectName(QStringLiteral("camSimulateNextMove"));
  m_next->setToolTip(tr("Moves the tool to the end of its move, or of the next move"));
  m_next->setAutoDefault(false);
  row->addWidget(m_next);
  m_slider = new QSlider(Qt::Horizontal);
  m_slider->setObjectName(QStringLiteral("camSimulateSlider"));
  m_slider->setMinimumWidth(320);
  m_slider->setToolTip(tr("The tool's place along the setup's toolpaths"));
  row->addWidget(m_slider, 1);
  layout->addLayout(row);

  // The readouts at the place, the run time, the pace and the graphics
  // (mitcad#3629).
  auto* form = new QFormLayout;
  m_workOffset = readout("camSimulateWorkOffset");
  form->addRow(tr("Work offset"), m_workOffset);
  m_tip = readout("camSimulateTip");
  m_tip->setToolTip(tr("The tool tip in the work offset's coordinates, in the program's units"));
  form->addRow(tr("Tool tip"), m_tip);
  m_spindle = readout("camSimulateSpindle");
  form->addRow(tr("Spindle speed"), m_spindle);
  m_feed = readout("camSimulateFeed");
  form->addRow(tr("Feed"), m_feed);
  m_runTime = readout("camSimulateRunTime");
  m_runTime->setWordWrap(true);
  m_runTime->setToolTip(
      tr("The moves at their feeds and the rapid rate, without acceleration, tool changes or controller time"));
  form->addRow(tr("Estimated run time"), m_runTime);
  m_rate = new QComboBox;
  m_rate->setObjectName(QStringLiteral("camSimulateRate"));
  m_rate->setToolTip(tr("How fast Play moves the tool along the toolpaths"));
  for (const double rate : cam::playbackRates()) {
    m_rate->addItem(QStringLiteral("%1×").arg(cam::shortNumber(rate)), rate);
    if (rate == 1.0) {
      m_rate->setCurrentIndex(m_rate->count() - 1);
    }
  }
  m_rate->setSizeAdjustPolicy(QComboBox::AdjustToContents);
  auto* rateRow = new QHBoxLayout;
  rateRow->addWidget(m_rate);
  rateRow->addStretch(1);
  form->addRow(tr("Playback speed"), rateRow);
  m_showTool = shown(tr("Tool"), "camSimulateShowTool", tr("Shows the cutter at the tool tip"));
  m_showHolder = shown(tr("Holder and spindle"), "camSimulateShowHolder",
                       tr("Shows the tool holder and the spindle round the tool"));
  m_showZones = shown(tr("Machine zones"), "camSimulateShowZones",
                      tr("Shows the machine's zones that the tool and the spindle keep out of"));
  m_showStock = shown(tr("Stock"), "camSimulateShowStock", tr("Shows the stock as cut so far"));
  auto* showRow = new QHBoxLayout;
  for (QCheckBox* box : {m_showTool, m_showHolder, m_showZones, m_showStock}) {
    showRow->addWidget(box);
    connect(box, &QCheckBox::toggled, this, [this] {
      qDebug().noquote() << QStringLiteral("CAM simulate graphics: tool %1, holder %2, zones %3, stock %4")
                                .arg(onOff(m_showTool), onOff(m_showHolder), onOff(m_showZones), onOff(m_showStock));
      emit graphicsChanged();
    });
  }
  showRow->addStretch(1);
  form->addRow(tr("Show"), showRow);
  m_colorByFeed = shown(tr("Color by feed"), "camSimulateColorByFeed",
                        tr("Colors the toolpaths' milling cuts by their feed, with the scale below"));
  m_colorByFeed->setChecked(false);
  form->addRow(QString(), m_colorByFeed);
  connect(m_colorByFeed, &QCheckBox::toggled, this, [this] {
    qDebug().noquote() << QStringLiteral("CAM simulate color by feed: %1").arg(onOff(m_colorByFeed));
    emit graphicsChanged();
  });
  layout->addLayout(form);

  m_feedScale = new QLabel;
  m_feedScale->setObjectName(QStringLiteral("camSimulateFeedScale"));
  m_feedScale->setTextFormat(Qt::RichText);
  m_feedScale->setWordWrap(true);
  m_feedScale->hide();
  layout->addWidget(m_feedScale);
  m_remaining = new QLabel;
  m_remaining->setObjectName(QStringLiteral("camSimulateRemaining"));
  m_remaining->setWordWrap(true);
  m_remaining->hide();
  layout->addWidget(m_remaining);
  m_legend = new QLabel;
  m_legend->setObjectName(QStringLiteral("camSimulateLegend"));
  m_legend->setTextFormat(Qt::RichText);
  m_legend->setWordWrap(true);
  m_legend->hide();
  layout->addWidget(m_legend);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  connect(m_play, &QPushButton::clicked, this, [this] { togglePlay(); });
  connect(m_next, &QPushButton::clicked, this, [this] { nextMove(); });
  connect(m_slider, &QSlider::valueChanged, this, [this](int value) { emit positionChanged(value); });
  connect(m_rate, &QComboBox::currentIndexChanged, this, [this] {
    qDebug().noquote() << QStringLiteral("CAM simulate playback speed: %1").arg(cam::shortNumber(playbackRate()));
  });
  m_timer.setInterval(kStepMs);
  connect(&m_timer, &QTimer::timeout, this, [this] { step(); });
}

void CamSimulateDialog::setPlayback(int points, const std::vector<int>& moveEnds) {
  pause();
  m_moveEnds = moveEnds;
  m_slider->setRange(0, std::max(0, points - 1));
  m_slider->setPageStep(std::max(1, points / 20));
  m_slider->setValue(0);
  emit positionChanged(0);
}

int CamSimulateDialog::position() const { return m_slider->value(); }

void CamSimulateDialog::setPositionText(const QString& text) { m_label->setText(text); }

void CamSimulateDialog::setReadouts(const QString& workOffset, const QString& tip, const QString& spindle,
                                    const QString& feed) {
  m_workOffset->setText(workOffset);
  m_tip->setText(tip);
  m_spindle->setText(spindle);
  m_feed->setText(feed);
}

void CamSimulateDialog::setRunTime(const QString& text) { m_runTime->setText(text); }

void CamSimulateDialog::setRemaining(const QString& text, const QList<QColor>& colors) {
  m_remaining->setText(text);
  m_remaining->setVisible(!text.isEmpty());
  const QStringList words{tr("Nothing left"), tr("A little left"), tr("More left"), tr("Cut into the part")};
  QStringList items;
  for (qsizetype k = 0; k < words.size() && k < colors.size(); ++k) {
    items << QStringLiteral("<span style=\"color:%1\">&#9632;</span>&nbsp;%2")
                 .arg(colors.at(k).name(), words.at(k).toHtmlEscaped());
  }
  m_legend->setText(items.join(QStringLiteral(" &nbsp; ")));
  m_legend->setVisible(!text.isEmpty() && !items.isEmpty());
}

void CamSimulateDialog::setGraphics(bool holder, bool zones) {
  m_showHolder->setVisible(holder);
  m_showZones->setVisible(zones);
}

bool CamSimulateDialog::showsTool() const { return m_showTool->isChecked(); }

bool CamSimulateDialog::showsHolder() const { return m_showHolder->isChecked(); }

bool CamSimulateDialog::showsZones() const { return m_showZones->isChecked(); }

bool CamSimulateDialog::showsStock() const { return m_showStock->isChecked(); }

bool CamSimulateDialog::colorsByFeed() const { return m_colorByFeed->isChecked(); }

void CamSimulateDialog::setFeedScale(const QList<std::pair<QColor, QString>>& scale) {
  m_feedScale->setText(cam::feedScaleHtml(tr("Feed"), scale));
  m_feedScale->setVisible(!scale.isEmpty());
}

double CamSimulateDialog::playbackRate() const { return m_rate->currentData().toDouble(); }

void CamSimulateDialog::nextMove() {
  pause();
  const int last = m_slider->maximum();
  const int from = m_slider->value();
  const int to = m_moveEnds.empty() ? std::min(last, from + 1) : cam::nextMoveEnd(m_moveEnds, from, last);
  qDebug().noquote() << QStringLiteral("CAM simulate next move from %1 to %2").arg(from).arg(to);
  m_slider->setValue(to);
}

void CamSimulateDialog::pause() {
  if (m_timer.isActive()) {
    m_timer.stop();
    qDebug().noquote() << QStringLiteral("CAM simulate paused at %1").arg(m_slider->value());
  }
  m_play->setText(tr("Play"));
}

void CamSimulateDialog::togglePlay() {
  if (m_timer.isActive()) {
    pause();
    return;
  }
  if (m_slider->value() >= m_slider->maximum()) {
    m_slider->setValue(0);
  }
  m_carry = 0.0;
  m_play->setText(tr("Pause"));
  m_timer.start();
  qDebug().noquote() << QStringLiteral("CAM simulate playing from %1 at %2×")
                            .arg(m_slider->value())
                            .arg(cam::shortNumber(playbackRate()));
}

void CamSimulateDialog::step() {
  // At the pace chosen now: a change while playing takes at the next step.
  const int advance = cam::playbackAdvance(m_slider->maximum() + 1, playbackRate(), m_carry);
  if (advance <= 0) {
    return;
  }
  const int next = std::min(m_slider->maximum(), m_slider->value() + advance);
  m_slider->setValue(next);
  if (next >= m_slider->maximum()) {
    m_timer.stop();
    m_play->setText(tr("Play"));
    qDebug().noquote() << QStringLiteral("CAM simulate played to the end");
  }
}

void CamSimulateDialog::hideEvent(QHideEvent* event) {
  m_timer.stop();
  m_play->setText(tr("Play"));
  QDialog::hideEvent(event);
}

} // namespace mitcad
