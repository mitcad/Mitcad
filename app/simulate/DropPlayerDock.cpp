// SPDX-License-Identifier: MIT
// The player of a drop study's motion (DropPlayerDock.hpp).
#include "DropPlayerDock.hpp"

#include <algorithm>
#include <cstddef>

#include <QCloseEvent>
#include <QHBoxLayout>
#include <QHideEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QSignalBlocker>
#include <QSlider>
#include <QToolButton>
#include <QWidget>

#include "../framework/Icons.hpp"
#include "../framework/UiSizes.hpp"
#include "DropResults.hpp"

namespace mitcad {
namespace {

// The motion plays in about this long (ms), a picture at most so long.
constexpr int kMotionMs = 4000;
constexpr int kLongestPictureMs = 100;
constexpr int kShortestPictureMs = 30;

// A key's name as the system writes it.
QString keyName(Qt::Key key) { return QKeySequence(key).toString(QKeySequence::NativeText); }

// A button that shows its icon alone.
QToolButton* button(const char* name, const QString& tip) {
  auto* made = new QToolButton;
  made->setObjectName(QString::fromLatin1(name));
  made->setToolButtonStyle(Qt::ToolButtonIconOnly);
  made->setIconSize(uiIconSize(16, 16));
  made->setToolTip(tip);
  return made;
}

} // namespace

DropPlayerDock::DropPlayerDock(QWidget* parent) : QDockWidget(tr("Motion"), parent) {
  setObjectName(QStringLiteral("dropPlayerDock"));
  setFeatures(QDockWidget::DockWidgetClosable | QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  setAllowedAreas(Qt::BottomDockWidgetArea | Qt::TopDockWidgetArea);
  auto* body = new QWidget;
  auto* row = new QHBoxLayout(body);
  row->setContentsMargins(8, 4, 8, 4);
  row->setSpacing(4);
  //: %1 a key's name, such as Home.
  QToolButton* start = button("dropPlayerStart", tr("To the start (%1)").arg(keyName(Qt::Key_Home)));
  start->setIcon(themeIcon(QStringLiteral("player-to-start")));
  start->setAccessibleName(tr("To the start"));
  // Its icon and its name: showPlaying.
  m_play = button("dropPlayerPlay",
                  //: %1 a key's name, such as Space.
                  tr("Plays the motion slowed down, or pauses it (%1)").arg(keyName(Qt::Key_Space)));
  //: %1 a key's name, such as End.
  QToolButton* end = button("dropPlayerEnd", tr("To the end (%1)").arg(keyName(Qt::Key_End)));
  end->setIcon(themeIcon(QStringLiteral("player-to-end")));
  end->setAccessibleName(tr("To the end"));
  m_slider = new QSlider(Qt::Horizontal);
  m_slider->setObjectName(QStringLiteral("dropPlayerSlider"));
  m_slider->setAccessibleName(tr("Time"));
  //: %1 and %2 keys' names: "Left" and "Right".
  m_slider->setToolTip(tr("The moment shown; %1 and %2 go to the one before and after")
                           .arg(keyName(Qt::Key_Left), keyName(Qt::Key_Right)));
  m_slider->setSingleStep(1);
  m_time = new QLabel;
  m_time->setObjectName(QStringLiteral("dropPlayerTime"));
  m_time->setTextFormat(Qt::PlainText);
  m_time->setToolTip(tr("The time since the start of the impact"));
  m_time->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
  m_time->setMinimumWidth(m_time->fontMetrics().averageCharWidth() * 16);
  row->addWidget(start);
  row->addWidget(m_play);
  row->addWidget(end);
  row->addWidget(m_slider, 1);
  row->addWidget(m_time);
  setWidget(body);

  m_timer.setTimerType(Qt::CoarseTimer);
  connect(&m_timer, &QTimer::timeout, this, [this] { step(); });
  connect(start, &QToolButton::clicked, this, [this] {
    pause();
    m_slider->setValue(0);
  });
  connect(end, &QToolButton::clicked, this, [this] {
    pause();
    m_slider->setValue(m_slider->maximum());
  });
  connect(m_play, &QToolButton::clicked, this, [this] {
    if (playing()) {
      pause();
    } else {
      play();
    }
  });
  // A hand on the slider takes the motion over.
  connect(m_slider, &QSlider::sliderPressed, this, [this] { pause(); });
  connect(m_slider, &QSlider::valueChanged, this, [this](int moment) {
    showMoment();
    emit momentChanged(moment);
  });
  showPlaying();
}

void DropPlayerDock::setMoments(const QString& study, const std::vector<double>& times, double end, int moment) {
  if (study != m_study || times != m_times) {
    pause();
  }
  m_study = study;
  m_times = times;
  m_end = end;
  //: %1 a study's name: "Motion of DropTest1".
  setWindowTitle(tr("Motion of %1").arg(study));
  const int last = std::max(0, static_cast<int>(times.size()) - 1);
  {
    const QSignalBlocker block(m_slider);
    m_slider->setRange(0, last);
    m_slider->setPageStep(std::max(1, last / 10));
    m_slider->setValue(std::clamp(moment, 0, last));
  }
  m_slider->setEnabled(last > 0);
  m_play->setEnabled(last > 0);
  showMoment();
}

int DropPlayerDock::moment() const { return m_slider->value(); }

void DropPlayerDock::play() {
  if (m_times.size() < 2) {
    return;
  }
  m_timer.setInterval(
      std::clamp(kMotionMs / static_cast<int>(m_times.size()), kShortestPictureMs, kLongestPictureMs));
  m_timer.start();
  showPlaying();
  emit playingChanged(true);
  if (m_slider->value() == m_slider->maximum()) {
    m_slider->setValue(0);
  }
}

void DropPlayerDock::pause() {
  if (!m_timer.isActive()) {
    return;
  }
  m_timer.stop();
  showPlaying();
  emit playingChanged(false);
}

void DropPlayerDock::step() {
  if (m_slider->value() < m_slider->maximum()) {
    m_slider->setValue(m_slider->value() + 1);
  }
  if (m_slider->value() >= m_slider->maximum()) {
    pause();
  }
}

void DropPlayerDock::showMoment() {
  const auto at = static_cast<std::size_t>(std::max(0, m_slider->value()));
  m_time->setText(at < m_times.size() ? simulate::dropMomentText(m_times[at], m_end) : QString());
}

void DropPlayerDock::showPlaying() {
  // The arrow and the bars of the live view's Resume and Pause. The text is
  // not drawn: it is the button's name for assistive technology.
  m_play->setIcon(themeIcon(playing() ? QStringLiteral("render-pause") : QStringLiteral("render-resume")));
  m_play->setText(playing() ? tr("Pause") : tr("Play"));
}

bool DropPlayerDock::event(QEvent* event) {
  // Its keys are its own while it has the focus, before the window's.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (key->modifiers() == Qt::NoModifier || key->modifiers() == Qt::KeypadModifier) {
      switch (key->key()) {
      case Qt::Key_Escape:
      case Qt::Key_Space:
      case Qt::Key_Left:
      case Qt::Key_Right:
      case Qt::Key_Home:
      case Qt::Key_End:
        event->accept();
        return true;
      default:
        break;
      }
    }
  }
  return QDockWidget::event(event);
}

void DropPlayerDock::keyPressEvent(QKeyEvent* event) {
  // What the focused button or the slider did not take.
  switch (event->key()) {
  case Qt::Key_Escape:
    close();
    return;
  case Qt::Key_Space:
    if (!event->isAutoRepeat()) {
      m_play->click();
    }
    return;
  case Qt::Key_Left:
  case Qt::Key_Right:
    pause();
    m_slider->setValue(m_slider->value() + (event->key() == Qt::Key_Right ? 1 : -1));
    return;
  case Qt::Key_Home:
  case Qt::Key_End:
    pause();
    m_slider->setValue(event->key() == Qt::Key_End ? m_slider->maximum() : 0);
    return;
  default:
    QDockWidget::keyPressEvent(event);
  }
}

void DropPlayerDock::closeEvent(QCloseEvent* event) {
  QDockWidget::closeEvent(event);
  emit closed();
}

void DropPlayerDock::hideEvent(QHideEvent* event) {
  pause();
  QDockWidget::hideEvent(event);
}

} // namespace mitcad
