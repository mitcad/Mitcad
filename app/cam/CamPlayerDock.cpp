// SPDX-License-Identifier: MIT
// Simulate's player for milling setups (CamPlayerDock.hpp).
#include "CamPlayerDock.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QAction>
#include <QCheckBox>
#include <QCloseEvent>
#include <QComboBox>
#include <QDebug>
#include <QHBoxLayout>
#include <QHelpEvent>
#include <QHideEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QActionGroup>
#include <QMenu>
#include <QPainter>
#include <QSettings>
#include <QShortcut>
#include <QSignalBlocker>
#include <QSlider>
#include <QStyleOptionSlider>
#include <QToolButton>
#include <QToolTip>
#include <QVBoxLayout>
#include <QWidget>

#include "../framework/Theme.hpp"

namespace mitcad {
namespace {

// A step of play every 33 ms; the slider in hundredths of a second.
constexpr int kStepMs = 33;
constexpr double kSliderPerSecond = 100.0;
// Max plays the whole program in this many seconds (when faster than
// 200x).
constexpr double kMaxSeconds = 10.0;

struct Speed {
  const char* text;
  double times; // 0: Max
};
constexpr Speed kSpeeds[] = {{"0.1x", 0.1}, {"0.5x", 0.5}, {"1x", 1.0},     {"2x", 2.0},  {"5x", 5.0},
                             {"10x", 10.0}, {"50x", 50.0}, {"200x", 200.0}, {"Max", 0.0}};
constexpr int kDefaultSpeed = 5; // 10x

// Times this close are the same (s).
constexpr double kSame = 1e-6;
// How near the mouse must be to a problem's mark (px); the mark is drawn
// in the error's line role, its words in the error's text role.
constexpr int kMarkReach = 4;

// The time slider with the problems' marks (simulation S5): a red line
// at each problem's start; hovering one says what it is.
class ProblemSlider : public QSlider {
public:
  ProblemSlider() : QSlider(Qt::Horizontal) {}

  // Each mark: where on the slider (0 to 1) and its words.
  void setMarks(std::vector<std::pair<double, QString>> marks) {
    m_marks = std::move(marks);
    update();
  }

protected:
  void paintEvent(QPaintEvent* event) override {
    QSlider::paintEvent(event);
    if (m_marks.empty()) {
      return;
    }
    QPainter painter(this);
    painter.setPen(QPen(themeColor(ColorRole::ErrorBorder, palette()), 2));
    for (const auto& mark : m_marks) {
      const int x = position(mark.first);
      painter.drawLine(x, 1, x, height() - 2);
    }
  }

  bool event(QEvent* event) override {
    if (event->type() == QEvent::ToolTip && !m_marks.empty()) {
      const auto* help = static_cast<QHelpEvent*>(event);
      QStringList near;
      for (const auto& mark : m_marks) {
        if (std::abs(position(mark.first) - help->pos().x()) <= kMarkReach && !near.contains(mark.second)) {
          near.append(mark.second);
        }
      }
      if (!near.isEmpty()) {
        QToolTip::showText(help->globalPos(), near.join(QLatin1Char('\n')), this);
        return true;
      }
    }
    return QSlider::event(event);
  }

private:
  // The x of a place on the slider (0 to 1): where the handle's middle is
  // then.
  int position(double share) const {
    QStyleOptionSlider option;
    initStyleOption(&option);
    const QRect groove = style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderGroove, this);
    const QRect handle = style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, this);
    const double left = groove.left() + handle.width() / 2.0;
    const double span = std::max(0.0, static_cast<double>(groove.width() - handle.width()));
    return static_cast<int>(std::lround(left + std::clamp(share, 0.0, 1.0) * span));
  }

  std::vector<std::pair<double, QString>> m_marks;
};

QLabel* readoutLabel(const char* name, const QString& tip) {
  auto* label = new QLabel(QStringLiteral("—"));
  label->setObjectName(QString::fromLatin1(name));
  label->setTextFormat(Qt::PlainText);
  label->setToolTip(tip);
  label->setTextInteractionFlags(Qt::TextSelectableByMouse);
  return label;
}

} // namespace

CamPlayerDock::CamPlayerDock(QWidget* parent) : QDockWidget(tr("Simulate"), parent) {
  setObjectName(QStringLiteral("camPlayerDock"));
  setFeatures(QDockWidget::DockWidgetClosable | QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  setAllowedAreas(Qt::BottomDockWidgetArea | Qt::TopDockWidgetArea);
  auto* body = new QWidget;
  body->setFocusPolicy(Qt::StrongFocus);
  auto* layout = new QVBoxLayout(body);
  layout->setContentsMargins(6, 4, 6, 4);
  layout->setSpacing(4);

  // The transport, the slider, the time and the speed.
  auto* row = new QHBoxLayout;
  row->setSpacing(2);
  QToolButton* start = transport("camPlayerStart", QStringLiteral("|◀"), tr("To the start (Home)"));
  QToolButton* previousChange =
      transport("camPlayerPreviousToolChange", QStringLiteral("T◀"), tr("To the tool change before"));
  QToolButton* previousOp =
      transport("camPlayerPreviousOperation", QStringLiteral("◀◀"), tr("To the operation's start, or the one before (Page Up)"));
  QToolButton* previousMove =
      transport("camPlayerPreviousMove", QStringLiteral("◀|"), tr("To the move's start, or the one before (Left)"));
  m_play = transport("camPlayerPlay", QStringLiteral("▶"), tr("Plays the program, or stops it (Space)"));
  QToolButton* nextMove = transport("camPlayerNextMove", QStringLiteral("|▶"), tr("To the next move (Right)"));
  QToolButton* nextOp = transport("camPlayerNextOperation", QStringLiteral("▶▶"), tr("To the next operation (Page Down)"));
  QToolButton* nextChange = transport("camPlayerNextToolChange", QStringLiteral("▶T"), tr("To the next tool change"));
  QToolButton* end = transport("camPlayerEnd", QStringLiteral("▶|"), tr("To the end (End)"));
  for (QToolButton* button : {start, previousChange, previousOp, previousMove, m_play, nextMove, nextOp, nextChange, end}) {
    row->addWidget(button);
  }
  m_previousProblem = transport("camPlayerPreviousProblem", QStringLiteral("◀!"), tr("To the problem before"));
  m_nextProblem = transport("camPlayerNextProblem", QStringLiteral("!▶"), tr("To the next problem"));
  row->addWidget(m_previousProblem);
  row->addWidget(m_nextProblem);
  m_reverse = new QCheckBox(tr("Reverse"));
  m_reverse->setObjectName(QStringLiteral("camPlayerReverse"));
  m_reverse->setToolTip(tr("Plays the program backwards"));
  row->addWidget(m_reverse);
  m_stopAtProblems = new QCheckBox(tr("Stop at Problems"));
  m_stopAtProblems->setObjectName(QStringLiteral("camPlayerStopAtProblems"));
  m_stopAtProblems->setToolTip(
      tr("Play stops where a problem begins: a gouge, a rapid into the stock, a limit or a holder hit"));
  m_stopAtProblems->setChecked(QSettings().value(QStringLiteral("camPlayer/stopAtProblems"), true).toBool());
  connect(m_stopAtProblems, &QCheckBox::toggled, this,
          [](bool on) { QSettings().setValue(QStringLiteral("camPlayer/stopAtProblems"), on); });
  row->addWidget(m_stopAtProblems);
  m_slider = new ProblemSlider;
  m_slider->setObjectName(QStringLiteral("camPlayerSlider"));
  m_slider->setMinimumWidth(240);
  m_slider->setToolTip(tr("The time in the program, the machine's"));
  row->addWidget(m_slider, 1);
  m_timeLabel = new QLabel;
  m_timeLabel->setObjectName(QStringLiteral("camPlayerTime"));
  m_timeLabel->setTextFormat(Qt::PlainText);
  m_timeLabel->setToolTip(
      tr("The time so far and the program's, at the machine's feeds and rapid rate; tool changes not timed"));
  row->addWidget(m_timeLabel);
  m_speed = new QComboBox;
  m_speed->setObjectName(QStringLiteral("camPlayerSpeed"));
  m_speed->setToolTip(tr("How fast it plays: 1x is the machine's time"));
  for (const Speed& s : kSpeeds) {
    m_speed->addItem(s.times > 0.0 ? QString::fromLatin1(s.text) : tr("Max"), s.times);
  }
  m_speed->setCurrentIndex(kDefaultSpeed);
  row->addWidget(m_speed);
  // What is drawn of the tool, kept per user.
  auto* display = new QToolButton;
  display->setObjectName(QStringLiteral("camPlayerDisplay"));
  display->setText(tr("Display"));
  display->setToolTip(tr("What Simulate draws of the tool"));
  display->setPopupMode(QToolButton::InstantPopup);
  auto* menu = new QMenu(display);
  const QSettings settings;
  const auto choice = [&](const char* name, const QString& text, const QString& tip, const char* key, bool on) {
    QAction* action = menu->addAction(text);
    action->setObjectName(QString::fromLatin1(name));
    action->setToolTip(tip);
    action->setCheckable(true);
    action->setChecked(settings.value(QStringLiteral("camPlayer/%1").arg(QLatin1String(key)), on).toBool());
    connect(action, &QAction::toggled, this, [this, key](bool checked) {
      QSettings().setValue(QStringLiteral("camPlayer/%1").arg(QLatin1String(key)), checked);
      emit displayChanged();
    });
    return action;
  };
  menu->setToolTipsVisible(true);
  m_showTool = choice("camPlayerShowTool", tr("Show Tool"), tr("The tool as solids: flutes, shank and holder"),
                      "showTool", true);
  m_showHolder = choice("camPlayerShowHolder", tr("Show Holder"),
                        tr("The holder, or the spindle nose without a library holder; off: the cutter or insert alone"),
                        "showHolder", true);
  m_seeThrough = choice("camPlayerSeeThrough", tr("See-Through Tool"), tr("The tool drawn see-through"),
                        "seeThrough", false);
  m_point = choice("camPlayerProgrammedPoint", tr("Programmed Point"),
                   tr("A cross at the point the program moves: the tool tip, a lathe tool's controlled point"),
                   "programmedPoint", true);
  // How fine the stock is: Coarse, Normal or Fine, read when Simulate
  // begins.
  menu->addSeparator();
  QMenu* detail = menu->addMenu(tr("Stock Detail"));
  detail->setObjectName(QStringLiteral("camPlayerStockDetail"));
  detail->setToolTipsVisible(true);
  auto* details = new QActionGroup(detail);
  const StockDetail current = stockDetail();
  const struct {
    const char* name;
    QString text;
    QString tip;
    StockDetail detail;
  } detailChoices[] = {
      {"camPlayerStockCoarse", tr("Coarse"), tr("An eighth of the smallest tool apart: quickest, walls lean"),
       StockDetail::Coarse},
      {"camPlayerStockNormal", tr("Normal"), tr("Down to 0.05 mm apart, at most a million points"), StockDetail::Normal},
      {"camPlayerStockFine", tr("Fine"), tr("Down to 0.02 mm apart, at most four million points: needs more memory"),
       StockDetail::Fine},
  };
  for (const auto& c : detailChoices) {
    QAction* action = detail->addAction(c.text);
    action->setObjectName(QString::fromLatin1(c.name));
    action->setToolTip(c.tip);
    action->setCheckable(true);
    action->setChecked(c.detail == current);
    details->addAction(action);
    const StockDetail chosen = c.detail;
    connect(action, &QAction::triggered, this, [this, chosen] {
      QSettings().setValue(QStringLiteral("camPlayer/stockDetail"), static_cast<int>(chosen));
      emit stockDetailChanged();
    });
  }
  display->setMenu(menu);
  row->addWidget(display);
  // The problems found, each a place to go to.
  m_problemsButton = new QToolButton;
  m_problemsButton->setObjectName(QStringLiteral("camPlayerProblems"));
  m_problemsButton->setPopupMode(QToolButton::InstantPopup);
  m_problemsButton->setMenu(new QMenu(m_problemsButton));
  m_problemsButton->menu()->setObjectName(QStringLiteral("camPlayerProblemsMenu"));
  row->addWidget(m_problemsButton);
  layout->addLayout(row);

  // The readouts.
  auto* readouts = new QHBoxLayout;
  readouts->setSpacing(14);
  m_work = readoutLabel("camPlayerWork", tr("The tool tip in the work coordinates (mm)"));
  m_machine = readoutLabel("camPlayerMachine", tr("The tool tip in the machine's coordinates (mm)"));
  m_feed = readoutLabel("camPlayerFeed", tr("The feed of the move"));
  m_spindle = readoutLabel("camPlayerSpindle", tr("The spindle's speed"));
  m_tool = readoutLabel("camPlayerTool", tr("The tool in the spindle"));
  m_operation = readoutLabel("camPlayerOperation", tr("The operation and its move"));
  m_action = readoutLabel("camPlayerAction", tr("What the machine does"));
  auto* workTitle = new QLabel(tr("Work:"));
  auto* machineTitle = new QLabel(tr("Machine:"));
  readouts->addWidget(workTitle);
  readouts->addWidget(m_work);
  readouts->addWidget(machineTitle);
  readouts->addWidget(m_machine);
  for (QLabel* label : {m_feed, m_spindle, m_tool, m_operation, m_action}) {
    readouts->addWidget(label);
  }
  readouts->addStretch(1);
  layout->addLayout(readouts);

  // The problem whose moves are on, in words.
  m_problem = new QLabel;
  m_problem->setObjectName(QStringLiteral("camPlayerProblem"));
  m_problem->setTextFormat(Qt::PlainText);
  m_problem->setWordWrap(true);
  m_problem->hide();
  layout->addWidget(m_problem);

  m_remaining = new QLabel;
  m_remaining->setObjectName(QStringLiteral("camPlayerRemaining"));
  m_remaining->setWordWrap(true);
  m_remaining->hide();
  layout->addWidget(m_remaining);
  m_legend = new QLabel;
  m_legend->setObjectName(QStringLiteral("camPlayerLegend"));
  m_legend->setTextFormat(Qt::RichText);
  m_legend->setWordWrap(true);
  m_legend->hide();
  layout->addWidget(m_legend);
  setWidget(body);

  connect(start, &QToolButton::clicked, this, [this] { setTime(0.0); });
  connect(end, &QToolButton::clicked, this, [this] { setTime(m_timeline.total); });
  connect(previousMove, &QToolButton::clicked, this, [this] { setTime(m_timeline.previousMove(m_time)); });
  connect(nextMove, &QToolButton::clicked, this, [this] { setTime(m_timeline.nextMove(m_time)); });
  connect(previousOp, &QToolButton::clicked, this, [this] { setTime(m_timeline.previousOperation(m_time)); });
  connect(nextOp, &QToolButton::clicked, this, [this] { setTime(m_timeline.nextOperation(m_time)); });
  connect(previousChange, &QToolButton::clicked, this, [this] { setTime(m_timeline.previousToolChange(m_time)); });
  connect(nextChange, &QToolButton::clicked, this, [this] { setTime(m_timeline.nextToolChange(m_time)); });
  connect(m_play, &QToolButton::clicked, this, [this] { togglePlay(); });
  connect(m_previousProblem, &QToolButton::clicked, this, [this] {
    if (const cam::PlayerProblem* p = previousProblem(m_time)) {
      setTime(p->time);
    }
  });
  connect(m_nextProblem, &QToolButton::clicked, this, [this] {
    if (const cam::PlayerProblem* p = nextProblem(m_time)) {
      setTime(p->time);
    }
  });
  // The slider's own keys would step it by a share of the time: the
  // player's keys go to the transport instead (eventFilter).
  m_slider->installEventFilter(this);
  m_keyButtons = {{Qt::Key_Left, previousMove}, {Qt::Key_Right, nextMove}, {Qt::Key_PageUp, previousOp},
                  {Qt::Key_PageDown, nextOp},   {Qt::Key_Home, start},       {Qt::Key_End, end}};
  connect(m_slider, &QSlider::valueChanged, this,
          [this](int value) { setTime(static_cast<double>(value) / kSliderPerSecond); });

  // The keys while the dock has the focus (not the 3D view's).
  const auto key = [this](const QKeySequence& sequence, QToolButton* button) {
    auto* shortcut = new QShortcut(sequence, this);
    shortcut->setContext(Qt::WidgetWithChildrenShortcut);
    connect(shortcut, &QShortcut::activated, button, &QToolButton::click);
  };
  key(QKeySequence(Qt::Key_Space), m_play);
  key(QKeySequence(Qt::Key_Left), previousMove);
  key(QKeySequence(Qt::Key_Right), nextMove);
  key(QKeySequence(Qt::Key_PageUp), previousOp);
  key(QKeySequence(Qt::Key_PageDown), nextOp);
  key(QKeySequence(Qt::Key_Home), start);
  key(QKeySequence(Qt::Key_End), end);
  // Escape closes it (event, keyPressEvent): a shortcut of its own would
  // clash with the window's Escape and neither would act.

  m_timer.setInterval(kStepMs);
  connect(&m_timer, &QTimer::timeout, this, [this] { step(); });
  showProblems();
}

QToolButton* CamPlayerDock::transport(const char* name, const QString& text, const QString& tip) {
  auto* button = new QToolButton;
  button->setObjectName(QString::fromLatin1(name));
  button->setText(text);
  button->setToolTip(tip);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::NoFocus);
  return button;
}

void CamPlayerDock::setTimeline(const cam::PlayerTimeline& timeline, const QString& setup) {
  stop();
  m_timeline = timeline;
  setWindowTitle(tr("Simulate: %1").arg(setup));
  {
    const QSignalBlocker block(m_slider);
    m_slider->setRange(0, static_cast<int>(std::ceil(m_timeline.total * kSliderPerSecond)));
    m_slider->setPageStep(std::max(1, m_slider->maximum() / 20));
    m_slider->setSingleStep(std::max(1, m_slider->maximum() / 500));
  }
  m_problems.clear();
  showProblems();
  m_time = -1.0;
  setTime(0.0);
}

void CamPlayerDock::setProblems(const std::vector<cam::PlayerProblem>& problems) {
  m_problems = problems;
  std::stable_sort(m_problems.begin(), m_problems.end(),
                   [](const cam::PlayerProblem& a, const cam::PlayerProblem& b) { return a.time < b.time; });
  showProblems();
  showProblemLine();
}

bool CamPlayerDock::stopAtProblems() const { return m_stopAtProblems->isChecked(); }

void CamPlayerDock::showProblems() {
  const int count = static_cast<int>(m_problems.size());
  std::vector<std::pair<double, QString>> marks;
  QMenu* menu = m_problemsButton->menu();
  menu->clear();
  for (const cam::PlayerProblem& p : m_problems) {
    marks.emplace_back(m_timeline.total > 0.0 ? p.time / m_timeline.total : 0.0, p.message);
    QAction* go = menu->addAction(QStringLiteral("%1  %2").arg(cam::timeText(p.time), p.message));
    const double time = p.time;
    connect(go, &QAction::triggered, this, [this, time] { setTime(time); });
  }
  static_cast<ProblemSlider*>(m_slider)->setMarks(std::move(marks));
  m_problemsButton->setText(count == 0 ? tr("No Problems") : tr("Problems (%1)").arg(count));
  m_problemsButton->setToolTip(count == 0 ? tr("The simulation found no problem")
                                          : tr("The problems the simulation found: choose one to go there"));
  m_problemsButton->setEnabled(count > 0);
  m_previousProblem->setEnabled(count > 0);
  m_nextProblem->setEnabled(count > 0);
}

void CamPlayerDock::showProblemLine() {
  QStringList on;
  for (const cam::PlayerProblem& p : m_problems) {
    if (m_time >= p.time - kSame && m_time <= p.end + kSame && !on.contains(p.message)) {
      on.append(p.message);
    }
  }
  // The error's text color by the palette shown now (a theme change
  // between two problems is followed).
  m_problem->setStyleSheet(
      QStringLiteral("color: %1;").arg(themeColor(ColorRole::ErrorText, m_problem->palette()).name()));
  m_problem->setText(on.isEmpty() ? QString() : QStringLiteral("⚠ ") + on.join(QStringLiteral("\n⚠ ")));
  m_problem->setVisible(!on.isEmpty());
}

const cam::PlayerProblem* CamPlayerDock::nextProblem(double time) const {
  for (const cam::PlayerProblem& p : m_problems) {
    if (p.time > time + kSame) {
      return &p;
    }
  }
  return nullptr;
}

const cam::PlayerProblem* CamPlayerDock::previousProblem(double time) const {
  for (auto p = m_problems.rbegin(); p != m_problems.rend(); ++p) {
    if (p->time < time - kSame) {
      return &*p;
    }
  }
  return nullptr;
}

void CamPlayerDock::setTime(double seconds) {
  const double t = std::clamp(seconds, 0.0, m_timeline.total);
  if (t == m_time) {
    return;
  }
  m_time = t;
  showTime();
  emit timeChanged(m_time);
}

void CamPlayerDock::showTime() {
  {
    const QSignalBlocker block(m_slider);
    m_slider->setValue(static_cast<int>(std::lround(m_time * kSliderPerSecond)));
  }
  showProblemLine();
}

void CamPlayerDock::setReadout(const cam::PlayerReadout& readout) {
  m_timeLabel->setText(readout.time);
  m_work->setText(readout.work);
  m_machine->setText(readout.machine);
  m_machine->setToolTip(m_timeline.turning ? tr("Not shown yet for lathe setups")
                        : m_timeline.machineOrigin
                            ? tr("The tool tip in the machine's coordinates (mm)")
                            : tr("Not known: the setup does not say where its work zero is on the machine"));
  m_feed->setText(readout.feed);
  m_spindle->setText(readout.spindle);
  m_tool->setText(readout.tool);
  m_operation->setText(readout.operation);
  m_action->setText(readout.action);
}

void CamPlayerDock::setRemaining(const QString& text, const QList<QColor>& colors) {
  m_remaining->setText(text);
  m_remaining->setVisible(!text.isEmpty());
  if (text.isEmpty() || colors.size() < 4) {
    m_legend->hide();
    return;
  }
  const auto swatch = [](const QColor& color, const QString& label) {
    return QStringLiteral("<span style=\"color:%1\">■</span> %2").arg(color.name(), label.toHtmlEscaped());
  };
  m_legend->setText(QStringList{swatch(colors.at(0), tr("stock")), swatch(colors.at(1), tr("a little left")),
                                swatch(colors.at(2), tr("more left")), swatch(colors.at(3), tr("cut into the part"))}
                        .join(QStringLiteral("&nbsp;&nbsp; ")));
  m_legend->show();
}

double CamPlayerDock::speed() const {
  const double times = m_speed->currentData().toDouble();
  if (times > 0.0) {
    return times;
  }
  return std::max(200.0, m_timeline.total / kMaxSeconds);
}

void CamPlayerDock::togglePlay() {
  if (m_timer.isActive()) {
    stop();
    return;
  }
  if (m_timeline.empty()) {
    return;
  }
  // From the end forwards (or the start backwards): from the other end.
  const bool backwards = m_reverse->isChecked();
  if (!backwards && m_time >= m_timeline.total) {
    setTime(0.0);
  } else if (backwards && m_time <= 0.0) {
    setTime(m_timeline.total);
  }
  m_play->setText(QStringLiteral("❚❚"));
  m_clock.start();
  m_timer.start();
}

void CamPlayerDock::stop() {
  m_timer.stop();
  if (m_play != nullptr) {
    m_play->setText(QStringLiteral("▶"));
  }
}

void CamPlayerDock::step() {
  // The real time since the last step, so that 1x keeps the machine's
  // time however long drawing takes.
  const double elapsed = static_cast<double>(m_clock.restart()) / 1000.0;
  const double direction = m_reverse->isChecked() ? -1.0 : 1.0;
  const double next = m_time + direction * elapsed * speed();
  // Stop at Problems: where the first problem on the way begins.
  if (m_stopAtProblems->isChecked()) {
    const cam::PlayerProblem* p = direction > 0.0 ? nextProblem(m_time) : previousProblem(m_time);
    if (p != nullptr && (direction > 0.0 ? p->time <= next : p->time >= next)) {
      setTime(p->time);
      stop();
      qInfo().noquote() << QStringLiteral("CAM player stopped at a problem: %1").arg(p->message);
      return;
    }
  }
  setTime(next);
  if ((direction > 0.0 && m_time >= m_timeline.total) || (direction < 0.0 && m_time <= 0.0)) {
    stop();
  }
}

bool CamPlayerDock::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_slider && (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride)) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (QToolButton* button = m_keyButtons.value(key->key(), nullptr); button != nullptr && key->modifiers() == Qt::NoModifier) {
      if (event->type() == QEvent::KeyPress) {
        button->click();
      }
      event->accept();
      return true;
    }
  }
  return QDockWidget::eventFilter(watched, event);
}

bool CamPlayerDock::event(QEvent* event) {
  // Escape is the dock's while it has the focus, before the window's.
  if (event->type() == QEvent::ShortcutOverride && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  return QDockWidget::event(event);
}

void CamPlayerDock::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Escape) {
    close();
    return;
  }
  QDockWidget::keyPressEvent(event);
}

void CamPlayerDock::closeEvent(QCloseEvent* event) {
  stop();
  QDockWidget::closeEvent(event);
  emit closed();
}

void CamPlayerDock::hideEvent(QHideEvent* event) {
  stop();
  QDockWidget::hideEvent(event);
}

CamPlayerDock::Display CamPlayerDock::display() const {
  return {m_showTool->isChecked(), m_showHolder->isChecked(), m_seeThrough->isChecked(), m_point->isChecked()};
}

CamPlayerDock::StockDetail CamPlayerDock::stockDetail() {
  const int value = QSettings().value(QStringLiteral("camPlayer/stockDetail"), static_cast<int>(StockDetail::Normal)).toInt();
  if (value == static_cast<int>(StockDetail::Coarse) || value == static_cast<int>(StockDetail::Fine)) {
    return static_cast<StockDetail>(value);
  }
  return StockDetail::Normal;
}

double CamPlayerDock::stockResolution(StockDetail detail) {
  switch (detail) {
  case StockDetail::Coarse:
    return 0.0;
  case StockDetail::Normal:
    return 0.05;
  case StockDetail::Fine:
    return 0.02;
  }
  return 0.05;
}

int CamPlayerDock::stockNodes(StockDetail detail) {
  switch (detail) {
  case StockDetail::Coarse:
    return 150000;
  case StockDetail::Normal:
    return 1000000;
  case StockDetail::Fine:
    return 4000000;
  }
  return 1000000;
}

} // namespace mitcad
