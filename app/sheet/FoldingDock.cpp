// SPDX-License-Identifier: MIT
// The Folding panel (FoldingDock.hpp).
#include "FoldingDock.hpp"

#include <algorithm>
#include <cmath>

#include <QCheckBox>
#include <QCloseEvent>
#include <QHBoxLayout>
#include <QHideEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QPushButton>
#include <QResizeEvent>
#include <QShortcut>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QSlider>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionSlider>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/Icons.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// A step of play every 33 ms; the slider in tenths of a percent.
constexpr int kStepMs = 33;
constexpr double kSliderPerPercent = 10.0;

QLabel* wordsLabel(const char* name) {
  auto* label = new QLabel;
  label->setObjectName(QString::fromLatin1(name));
  label->setTextFormat(Qt::PlainText);
  label->setTextInteractionFlags(Qt::TextSelectableByMouse);
  return label;
}

// A key's name as the system writes it.
QString keyName(Qt::Key key) { return QKeySequence(key).toString(QKeySequence::NativeText); }

QStringList translated(const QStringList& messages) {
  QStringList out;
  for (const QString& message : messages) {
    out << modelMessage(message);
  }
  return out;
}

} // namespace

FoldingDock::FoldingDock(QWidget* parent) : QDockWidget(tr("Folding"), parent) {
  setObjectName(QStringLiteral("foldingDock"));
  setFeatures(QDockWidget::DockWidgetClosable | QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  setAllowedAreas(Qt::BottomDockWidgetArea | Qt::TopDockWidgetArea);
  auto* body = new QWidget;
  body->setFocusPolicy(Qt::StrongFocus);
  setFocusProxy(body);
  auto* layout = new QVBoxLayout(body);
  layout->setContentsMargins(8, 4, 8, 4);
  layout->setSpacing(4);

  auto* row = new QHBoxLayout;
  row->setSpacing(4);
  // The %1 of the tooltips: a key's name, such as Home.
  QToolButton* start = transport("foldingStart", QStringLiteral("player-to-start"), tr("Flat Pattern"),
                                 tr("To the flat pattern (%1)").arg(keyName(Qt::Key_Home)));
  QToolButton* previous = transport("foldingPreviousFold", QStringLiteral("player-step-back"), tr("Previous Fold"),
                                    tr("To the fold's start, or the one before (%1)").arg(keyName(Qt::Key_Left)));
  m_play = transport("foldingPlay", QStringLiteral("render-resume"), tr("Play"),
                     tr("Folds the sheet, or pauses it (%1)").arg(keyName(Qt::Key_Space)));
  QToolButton* next = transport("foldingNextFold", QStringLiteral("player-step-on"), tr("Next Fold"),
                                tr("To the fold's end (%1)").arg(keyName(Qt::Key_Right)));
  QToolButton* end = transport("foldingEnd", QStringLiteral("player-to-end"), tr("Finished Part"),
                               tr("To the finished part (%1)").arg(keyName(Qt::Key_End)));
  for (QToolButton* button : {start, previous, m_play, next, end}) {
    row->addWidget(button);
  }
  m_slider = new QSlider(Qt::Horizontal);
  m_slider->setObjectName(QStringLiteral("foldingSlider"));
  m_slider->setAccessibleName(tr("Folding"));
  m_slider->setToolTip(tr("How far the sheet is folded: from the flat pattern to the finished part"));
  m_slider->setMinimumWidth(160);
  m_slider->setRange(0, static_cast<int>(100.0 * kSliderPerPercent));
  m_slider->setPageStep(static_cast<int>(5.0 * kSliderPerPercent));
  m_slider->setFocusPolicy(Qt::StrongFocus);
  row->addWidget(m_slider, 1);
  m_percentLabel = wordsLabel("foldingPercent");
  m_percentLabel->setToolTip(tr("0\u00a0% is the flat pattern, 100\u00a0% the finished part"));
  m_percentLabel->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
  m_percentLabel->setMinimumWidth(m_percentLabel->fontMetrics().horizontalAdvance(sheet::percentText(100.0)));
  row->addWidget(m_percentLabel);
  m_together = new QCheckBox(tr("Fold all at once"));
  m_together->setObjectName(QStringLiteral("foldingTogether"));
  m_together->setToolTip(tr("Turns every fold together instead of one after the other in the Bend Order"));
  row->addWidget(m_together);
  layout->addLayout(row);

  auto* told = new QHBoxLayout;
  told->setSpacing(12);
  m_fold = wordsLabel("foldingFold");
  m_fold->setToolTip(tr("The fold under way by its number in the Bend Order, and its angle now"));
  told->addWidget(m_fold);
  m_find = new QPushButton(tr("Find Collision"));
  m_find->setObjectName(QStringLiteral("foldingFindCollision"));
  m_find->setAutoDefault(false);
  m_find->setToolTip(tr("Looks for the first stage where the sheet runs into itself; tools and dies are not looked at"));
  told->addWidget(m_find);
  m_found = wordsLabel("foldingCollision");
  m_found->setWordWrap(true);
  told->addWidget(m_found, 1);
  layout->addLayout(told);

  m_notes = wordsLabel("foldingNotes");
  m_notes->setWordWrap(true);
  m_notes->hide();
  layout->addWidget(m_notes);
  setWidget(body);

  connect(start, &QToolButton::clicked, this, [this] {
    stop();
    setPercent(0.0);
  });
  connect(end, &QToolButton::clicked, this, [this] {
    stop();
    setPercent(100.0);
  });
  connect(previous, &QToolButton::clicked, this, [this] {
    stop();
    setPercent(m_state.previousStop(m_percent));
  });
  connect(next, &QToolButton::clicked, this, [this] {
    stop();
    setPercent(m_state.nextStop(m_percent));
  });
  connect(m_play, &QToolButton::clicked, this, [this] { togglePlay(); });
  connect(m_find, &QPushButton::clicked, this, [this] {
    stop();
    emit collisionAsked();
  });
  connect(m_together, &QCheckBox::toggled, this, [this](bool on) {
    stop();
    emit togetherChanged(on);
  });
  connect(m_slider, &QSlider::sliderPressed, this, [this] { stop(); });
  connect(m_slider, &QSlider::valueChanged, this,
          [this](int value) { setPercent(static_cast<double>(value) / kSliderPerPercent); });

  // The slider's own arrow keys would move it by a tenth of a percent: the
  // panel's keys go to the transport instead (eventFilter).
  m_slider->installEventFilter(this);
  m_keyButtons = {{Qt::Key_Left, previous}, {Qt::Key_Right, next}, {Qt::Key_Home, start}, {Qt::Key_End, end}};
  // The keys while the panel has the focus (not the 3D view's). Space on
  // Fold all at once and Find Collision stays theirs.
  const auto key = [this](const QKeySequence& sequence, QToolButton* button) {
    auto* shortcut = new QShortcut(sequence, this);
    shortcut->setContext(Qt::WidgetWithChildrenShortcut);
    connect(shortcut, &QShortcut::activated, button, &QToolButton::click);
  };
  key(QKeySequence(Qt::Key_Space), m_play);
  key(QKeySequence(Qt::Key_Left), previous);
  key(QKeySequence(Qt::Key_Right), next);
  key(QKeySequence(Qt::Key_Home), start);
  key(QKeySequence(Qt::Key_End), end);
  m_together->installEventFilter(this);
  m_find->installEventFilter(this);
  // Escape closes it (event, keyPressEvent): a shortcut of its own would
  // clash with the window's Escape and neither would act.

  m_timer.setInterval(kStepMs);
  connect(&m_timer, &QTimer::timeout, this, [this] { step(); });
  m_places.setSingleShot(true);
  m_places.setInterval(0);
  connect(&m_places, &QTimer::timeout, this, [this] { logPlaces(); });
  showPercent();
}

QToolButton* FoldingDock::transport(const char* name, const QString& icon, const QString& label, const QString& tip) {
  auto* button = new QToolButton;
  button->setObjectName(QString::fromLatin1(name));
  button->setIcon(themeIcon(icon));
  button->setIconSize(uiIconSize(16, 16));
  button->setAccessibleName(label);
  button->setToolTip(tip);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::NoFocus);
  return button;
}

void FoldingDock::setSheet(const QString& name) {
  stop();
  setWindowTitle(tr("Folding: %1").arg(name));
  m_state = sheet::FoldingState();
  m_percent = 100.0;
  setCollision(sheet::FoldingCollision(), false);
  showPercent();
}

void FoldingDock::setState(const sheet::FoldingState& state) {
  m_state = state;
  const QString words = state.words();
  if (words != m_fold->text()) {
    m_fold->setText(words);
  }
  const QString notes = translated(state.notes).join(QLatin1Char(' '));
  if (notes != m_notes->text()) {
    m_notes->setText(notes);
    m_notes->setVisible(!notes.isEmpty());
  }
}

void FoldingDock::setCollision(const sheet::FoldingCollision& found, bool known) {
  QStringList words;
  if (known) {
    words << found.words();
    words += translated(found.notes);
  }
  m_found->setText(words.join(QLatin1Char(' ')));
}

bool FoldingDock::together() const { return m_together->isChecked(); }

void FoldingDock::setPercent(double percent) {
  const double at = std::clamp(percent, 0.0, 100.0);
  if (at == m_percent) {
    return;
  }
  m_percent = at;
  showPercent();
  emit placeChanged(m_percent);
}

void FoldingDock::showPercent() {
  {
    const QSignalBlocker block(m_slider);
    m_slider->setValue(static_cast<int>(std::lround(m_percent * kSliderPerPercent)));
  }
  m_percentLabel->setText(sheet::percentText(m_percent));
}

void FoldingDock::togglePlay() {
  if (playing()) {
    stop();
    return;
  }
  if (m_percent >= 100.0) {
    setPercent(0.0);
  }
  m_play->setIcon(themeIcon(QStringLiteral("render-pause")));
  m_play->setAccessibleName(tr("Pause"));
  m_clock.start();
  m_timer.start();
  qDebug().noquote() << QStringLiteral("Folding plays");
}

void FoldingDock::stop() {
  if (!playing()) {
    return;
  }
  m_timer.stop();
  m_play->setIcon(themeIcon(QStringLiteral("render-resume")));
  m_play->setAccessibleName(tr("Play"));
  qDebug().noquote() << QStringLiteral("Folding pauses at %1 %").arg(m_percent, 0, 'f', 1);
}

void FoldingDock::step() {
  const double seconds = static_cast<double>(m_clock.restart()) / 1000.0;
  const double whole = sheet::playSeconds(m_state.steps, together());
  setPercent(m_percent + 100.0 * seconds / whole);
  if (m_percent >= 100.0) {
    stop();
  }
}

bool FoldingDock::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (watched == m_slider) {
      QToolButton* button = m_keyButtons.value(key->key(), nullptr);
      if (button != nullptr && key->modifiers() == Qt::NoModifier) {
        if (event->type() == QEvent::KeyPress) {
          button->click();
        }
        event->accept();
        return true;
      }
    } else if (event->type() == QEvent::ShortcutOverride && key->key() == Qt::Key_Space) {
      event->accept(); // the focused check box's or button's own
      return true;
    }
  }
  if (watched == m_slider && event->type() == QEvent::Wheel && !m_slider->hasFocus()) {
    event->ignore(); // no value changed by scrolling past it
    return true;
  }
  return QDockWidget::eventFilter(watched, event);
}

bool FoldingDock::event(QEvent* event) {
  // Escape is the dock's while it has the focus, before the window's.
  if (event->type() == QEvent::ShortcutOverride && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  if (event->type() == QEvent::LayoutRequest || event->type() == QEvent::Move) {
    m_places.start();
  }
  return QDockWidget::event(event);
}

void FoldingDock::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Escape) {
    close();
    return;
  }
  QDockWidget::keyPressEvent(event);
}

void FoldingDock::closeEvent(QCloseEvent* event) {
  stop();
  QDockWidget::closeEvent(event);
  emit closed();
}

void FoldingDock::hideEvent(QHideEvent* event) {
  stop();
  QDockWidget::hideEvent(event);
}

void FoldingDock::showEvent(QShowEvent* event) {
  QDockWidget::showEvent(event);
  m_places.start();
}

void FoldingDock::resizeEvent(QResizeEvent* event) {
  QDockWidget::resizeEvent(event);
  m_places.start();
}

void FoldingDock::logPlaces() {
  if (!isVisible() || m_slider->width() <= 0) {
    return;
  }
  QStyleOptionSlider option;
  option.initFrom(m_slider);
  option.orientation = Qt::Horizontal;
  option.minimum = m_slider->minimum();
  option.maximum = m_slider->maximum();
  const QRect groove = m_slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderGroove, m_slider);
  const QRect handle = m_slider->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, m_slider);
  const double span = std::max(0, groove.width() - handle.width());
  QStringList places;
  for (const int percent : {0, 25, 50, 75, 100}) {
    const int x = static_cast<int>(std::lround(groove.left() + handle.width() / 2.0 + span * percent / 100.0));
    const QPoint at = m_slider->mapTo(window(), QPoint(x, m_slider->height() / 2));
    places << QStringLiteral("Folding slider %1 % at %2,%3").arg(percent).arg(at.x()).arg(at.y());
  }
  const QString logged = places.join(QLatin1Char('\n'));
  if (logged == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = logged;
  for (const QString& place : places) {
    qDebug().noquote() << place;
  }
}

} // namespace mitcad
