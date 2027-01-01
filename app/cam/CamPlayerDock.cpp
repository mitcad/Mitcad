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
#include <QDoubleSpinBox>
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

#include "../framework/Icons.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"
#include "CamFeedColor.hpp"
#include "CamLengthBox.hpp"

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
  layout->setContentsMargins(8, 4, 8, 4);
  layout->setSpacing(4);

  // The transport, the slider, the time and the speed.
  auto* row = new QHBoxLayout;
  row->setSpacing(4);
  // The %1 of the tooltips: a key's name, "To the start (Home)".
  QToolButton* start = transport("camPlayerStart", QStringLiteral("player-to-start"), tr("To the Start"),
                                 tr("To the start (%1)").arg(nativeKeyText(Qt::Key_Home)));
  QToolButton* previousChange =
      transport("camPlayerPreviousToolChange", QStringLiteral("player-previous-tool-change"),
                tr("Previous Tool Change"), tr("To the tool change before"));
  QToolButton* previousOp =
      transport("camPlayerPreviousOperation", QStringLiteral("player-previous-operation"), tr("Previous Operation"),
                tr("To the operation's start, or the one before (%1)").arg(nativeKeyText(Qt::Key_PageUp)));
  QToolButton* previousMove =
      transport("camPlayerPreviousMove", QStringLiteral("player-step-back"), tr("Previous Move"),
                tr("To the move's start, or the one before (%1)").arg(nativeKeyText(Qt::Key_Left)));
  // Its icon and its name: showPlaying.
  m_play = transport("camPlayerPlay", QStringLiteral("render-resume"), tr("Play"),
                     tr("Plays the program, or stops it (%1)").arg(nativeKeyText(Qt::Key_Space)));
  QToolButton* nextMove = transport("camPlayerNextMove", QStringLiteral("player-step-on"), tr("Next Move"),
                                    tr("To the next move (%1)").arg(nativeKeyText(Qt::Key_Right)));
  QToolButton* nextOp =
      transport("camPlayerNextOperation", QStringLiteral("player-next-operation"), tr("Next Operation"),
                tr("To the next operation (%1)").arg(nativeKeyText(Qt::Key_PageDown)));
  QToolButton* nextChange = transport("camPlayerNextToolChange", QStringLiteral("player-next-tool-change"),
                                      tr("Next Tool Change"), tr("To the next tool change"));
  QToolButton* end = transport("camPlayerEnd", QStringLiteral("player-to-end"), tr("To the End"),
                               tr("To the end (%1)").arg(nativeKeyText(Qt::Key_End)));
  for (QToolButton* button : {start, previousChange, previousOp, previousMove, m_play, nextMove, nextOp, nextChange, end}) {
    row->addWidget(button);
  }
  m_previousProblem = transport("camPlayerPreviousProblem", QStringLiteral("player-previous-problem"),
                                tr("Previous Problem"), tr("To the problem before"));
  m_nextProblem = transport("camPlayerNextProblem", QStringLiteral("player-next-problem"), tr("Next Problem"),
                            tr("To the next problem"));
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
  display->setToolTip(tr("What Simulate draws and in which colors"));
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
  m_showTable = choice("camPlayerShowTable", tr("Show Table"),
                       tr("The machine's table under the stock, when Edit Machine has one"), "showTable", true);
  m_showFixtures = choice("camPlayerShowFixtures", tr("Show Fixtures"),
                          tr("The setup's fixtures: the vise, clamps or plate that hold the stock"), "showFixtures", true);
  m_seeThroughFixtures = choice("camPlayerSeeThroughFixtures", tr("See-Through Fixtures"),
                                tr("See the stock behind the jaws and clamps"), "seeThroughFixtures", false);
  // A milling setup's (setTimeline).
  m_colorByFeed = choice("camPlayerColorByFeed", tr("Color by Feed"),
                         tr("The toolpaths' cuts colored by their feed, with the scale under the readouts"),
                         "colorByFeed", false);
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
      // Their tips have a length: setLengthUnit.
      {"camPlayerStockNormal", tr("Normal"), QString(), StockDetail::Normal},
      {"camPlayerStockFine", tr("Fine"), QString(), StockDetail::Fine},
  };
  for (const auto& c : detailChoices) {
    QAction* action = detail->addAction(c.text);
    action->setObjectName(QString::fromLatin1(c.name));
    action->setToolTip(c.tip);
    action->setCheckable(true);
    action->setChecked(c.detail == current);
    details->addAction(action);
    if (c.detail == StockDetail::Normal) {
      m_stockNormal = action;
    } else if (c.detail == StockDetail::Fine) {
      m_stockFine = action;
    }
    const StockDetail chosen = c.detail;
    connect(action, &QAction::triggered, this, [this, chosen] {
      QSettings().setValue(QStringLiteral("camPlayer/stockDetail"), static_cast<int>(chosen));
      emit stockDetailChanged();
    });
  }
  // How the stock is coloured (S6), kept per user.
  QMenu* colour = menu->addMenu(tr("Stock Color"));
  colour->setObjectName(QStringLiteral("camPlayerStockColour"));
  colour->setToolTipsVisible(true);
  auto* colours = new QActionGroup(colour);
  const StockColour currentColour = stockColour();
  const struct {
    const char* name;
    QString text;
    QString tip;
    StockColour colour;
  } colourChoices[] = {
      {"camPlayerColourComparison", tr("Comparison"),
       tr("The stock against the part at every place: left, within the leftover stock, cut into the part"),
       StockColour::Comparison},
      {"camPlayerColourThickness", tr("Thickness"), tr("At the end, the material left over the part by its thickness"),
       StockColour::Thickness},
      {"camPlayerColourPlain", tr("Plain"), tr("The stock in one color"), StockColour::Plain},
  };
  for (const auto& c : colourChoices) {
    QAction* action = colour->addAction(c.text);
    action->setObjectName(QString::fromLatin1(c.name));
    action->setToolTip(c.tip);
    action->setCheckable(true);
    action->setChecked(c.colour == currentColour);
    colours->addAction(action);
    const StockColour chosen = c.colour;
    connect(action, &QAction::triggered, this, [this, chosen] {
      QSettings().setValue(QStringLiteral("camPlayer/stockColour"), static_cast<int>(chosen));
      emit displayChanged();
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
  readouts->setSpacing(16);
  m_work = readoutLabel("camPlayerWork", tr("The tool tip in the work coordinates (%1)").arg(QStringLiteral("mm")));
  m_machine =
      readoutLabel("camPlayerMachine", tr("The tool tip in the machine's coordinates (%1)").arg(QStringLiteral("mm")));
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

  // Leftover Stock and Tolerance (S6).
  m_compare = new QWidget;
  m_compare->setObjectName(QStringLiteral("camPlayerCompare"));
  auto* compareRow = new QHBoxLayout(m_compare);
  compareRow->setContentsMargins(0, 0, 0, 0);
  const auto lengthBox = [this](const char* name, double low, double value, const QString& tip) {
    auto* box = new cam::CamLengthBox(low, 100.0, 3, 0.05);
    box->setObjectName(QString::fromLatin1(name));
    box->setMillimetres(value);
    box->setToolTip(tip);
    box->setKeyboardTracking(false);
    connect(box, &QDoubleSpinBox::valueChanged, this, [this] { emit compareChanged(); });
    return box;
  };
  m_leftover = lengthBox("camPlayerLeftover", 0.0, 0.0,
                         tr("The stock you expect to be left on the part, e.g. a roughing operation's Stock to Leave"));
  m_tolerance = lengthBox("camPlayerTolerance", 0.001, 0.05, tr("How far from the leftover stock still counts as within it"));
  m_leftoverNote = new QLabel;
  m_leftoverNote->setObjectName(QStringLiteral("camPlayerLeftoverNote"));
  compareRow->addWidget(new QLabel(tr("Leftover Stock:")));
  compareRow->addWidget(m_leftover);
  compareRow->addWidget(new QLabel(tr("Tolerance:")));
  compareRow->addWidget(m_tolerance);
  compareRow->addWidget(m_leftoverNote);
  compareRow->addStretch(1);
  // Stock to Model and the worst places (S6-3).
  m_stockToModel = new QToolButton;
  m_stockToModel->setObjectName(QStringLiteral("camPlayerStockToModel"));
  m_stockToModel->setText(tr("Stock to Model"));
  m_stockToModel->setToolTip(tr("Point at the stock: the shortest distance from there to the part, negative where it "
                                "is cut into"));
  m_stockToModel->setCheckable(true);
  connect(m_stockToModel, &QToolButton::toggled, this, [this](bool on) {
    m_stockToModelValue->setText(on ? tr("point at the stock") : QString());
    emit stockToModelToggled(on);
  });
  m_stockToModelValue = new QLabel;
  m_stockToModelValue->setObjectName(QStringLiteral("camPlayerStockToModelValue"));
  m_stockToModelValue->setMinimumWidth(m_stockToModelValue->fontMetrics().horizontalAdvance(QStringLiteral("not judged (under an overhang)")));
  m_frameLeft = new QToolButton;
  m_frameLeft->setObjectName(QStringLiteral("camPlayerFrameLeftover"));
  m_frameLeft->setText(tr("Frame Worst Leftover"));
  m_frameLeft->setToolTip(tr("Show the place with the most material left over the leftover stock"));
  m_frameLeft->setEnabled(false);
  connect(m_frameLeft, &QToolButton::clicked, this, [this] { emit frameWorst(false); });
  m_frameGouge = new QToolButton;
  m_frameGouge->setObjectName(QStringLiteral("camPlayerFrameGouge"));
  m_frameGouge->setText(tr("Frame Worst Gouge"));
  m_frameGouge->setToolTip(tr("Show the place cut deepest into the part"));
  m_frameGouge->setEnabled(false);
  connect(m_frameGouge, &QToolButton::clicked, this, [this] { emit frameWorst(true); });
  compareRow->addWidget(m_stockToModel);
  compareRow->addWidget(m_stockToModelValue);
  compareRow->addWidget(m_frameLeft);
  compareRow->addWidget(m_frameGouge);
  m_compare->hide();
  layout->addWidget(m_compare);

  // The section (I8): the stock cut along X, Y or Z where the box and the
  // slider put it, the reading at the mouse beside it.
  m_section = new QWidget;
  m_section->setObjectName(QStringLiteral("camPlayerSection"));
  auto* sectionRow = new QHBoxLayout(m_section);
  sectionRow->setContentsMargins(0, 0, 0, 0);
  m_sectionOn = new QToolButton;
  m_sectionOn->setObjectName(QStringLiteral("camPlayerSectionOn"));
  m_sectionOn->setText(tr("Section"));
  m_sectionOn->setToolTip(tr("Cut the stock and the part at a plane to see depths and wall thickness"));
  m_sectionOn->setCheckable(true);
  m_sectionAxis = new QComboBox;
  m_sectionAxis->setObjectName(QStringLiteral("camPlayerSectionAxis"));
  m_sectionAxis->setToolTip(tr("The plane square to the setup's X, Y or Z axis"));
  for (const QString& axis : {QStringLiteral("X"), QStringLiteral("Y"), QStringLiteral("Z")}) {
    m_sectionAxis->addItem(axis, axis);
  }
  m_sectionAxis->setCurrentIndex(1);
  m_sectionAt = new cam::CamLengthBox(0.0, 100.0, 3, 0.5); // its range: setSectionRange
  m_sectionAt->setObjectName(QStringLiteral("camPlayerSectionAt"));
  m_sectionAt->setToolTip(tr("Where the plane is, in the setup's work coordinates"));
  m_sectionAt->setKeyboardTracking(false);
  m_sectionSlider = new QSlider(Qt::Horizontal);
  m_sectionSlider->setObjectName(QStringLiteral("camPlayerSectionSlider"));
  m_sectionSlider->setRange(0, 1000);
  m_sectionSlider->setMinimumWidth(120);
  m_sectionFlip = new QToolButton;
  m_sectionFlip->setObjectName(QStringLiteral("camPlayerSectionFlip"));
  m_sectionFlip->setText(tr("Flip"));
  m_sectionFlip->setToolTip(tr("Keep the other side of the plane"));
  m_sectionFlip->setCheckable(true);
  m_sectionValue = new QLabel;
  m_sectionValue->setObjectName(QStringLiteral("camPlayerSectionValue"));
  for (QWidget* widget : {static_cast<QWidget*>(m_sectionOn), static_cast<QWidget*>(m_sectionAxis),
                          static_cast<QWidget*>(m_sectionAt), static_cast<QWidget*>(m_sectionSlider),
                          static_cast<QWidget*>(m_sectionFlip)}) {
    sectionRow->addWidget(widget);
  }
  sectionRow->addWidget(m_sectionValue, 1);
  const auto sectionWidgets = [this](bool on) {
    for (QWidget* widget : {static_cast<QWidget*>(m_sectionAxis), static_cast<QWidget*>(m_sectionAt),
                            static_cast<QWidget*>(m_sectionSlider), static_cast<QWidget*>(m_sectionFlip)}) {
      widget->setEnabled(on);
    }
    m_sectionValue->setText(on ? tr("point at the cut face") : QString());
  };
  sectionWidgets(false);
  connect(m_sectionOn, &QToolButton::toggled, this, [this, sectionWidgets](bool on) {
    sectionWidgets(on);
    emit sectionChanged();
  });
  connect(m_sectionAxis, &QComboBox::currentIndexChanged, this, [this](int axis) {
    const std::size_t k = static_cast<std::size_t>(std::clamp(axis, 0, 2));
    placeSection((m_sectionLow[k] + m_sectionHigh[k]) / 2.0);
    emit sectionChanged();
  });
  connect(m_sectionAt, &QDoubleSpinBox::valueChanged, this, [this] {
    placeSection(m_sectionAt->millimetres());
    emit sectionChanged();
  });
  connect(m_sectionSlider, &QSlider::valueChanged, this, [this](int value) {
    const std::size_t k = static_cast<std::size_t>(std::clamp(m_sectionAxis->currentIndex(), 0, 2));
    placeSection(m_sectionLow[k] + (m_sectionHigh[k] - m_sectionLow[k]) * value / 1000.0);
    emit sectionChanged();
  });
  connect(m_sectionFlip, &QToolButton::toggled, this, [this] { emit sectionChanged(); });
  m_section->hide();
  layout->addWidget(m_section);
  setLengthUnit(m_lengthUnit);

  m_feedScale = new QLabel;
  m_feedScale->setObjectName(QStringLiteral("camPlayerFeedScale"));
  m_feedScale->setTextFormat(Qt::RichText);
  m_feedScale->setWordWrap(true);
  m_feedScale->hide();
  layout->addWidget(m_feedScale);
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

// A button that shows its icon alone; its text is not drawn, it is the
// button's name for assistive technology.
QToolButton* CamPlayerDock::transport(const char* name, const QString& icon, const QString& text, const QString& tip) {
  auto* button = new QToolButton;
  button->setObjectName(QString::fromLatin1(name));
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setIcon(themeIcon(icon));
  button->setIconSize(uiIconSize(16, 16));
  button->setText(text);
  button->setToolTip(tip);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::NoFocus);
  return button;
}

void CamPlayerDock::setTimeline(const cam::PlayerTimeline& timeline, const QString& setup) {
  stop();
  m_timeline = timeline;
  // A lathe's feeds are per revolution.
  m_colorByFeed->setVisible(!timeline.turning);
  setWindowTitle(tr("Simulate: %1").arg(setup));
  {
    const QSignalBlocker block(m_slider);
    m_slider->setRange(0, static_cast<int>(std::ceil(m_timeline.total * kSliderPerSecond)));
    m_slider->setPageStep(std::max(1, m_slider->maximum() / 20));
    m_slider->setSingleStep(std::max(1, m_slider->maximum() / 500));
  }
  m_problems.clear();
  m_problemsChecked = false;
  showProblems();
  m_time = -1.0;
  setTime(0.0);
}

void CamPlayerDock::clear() {
  stop();
  m_timeline = cam::PlayerTimeline{};
  setWindowTitle(tr("Simulate"));
  {
    const QSignalBlocker block(m_slider);
    m_slider->setRange(0, 0);
  }
  m_problems.clear();
  m_problemsChecked = false;
  m_fixturesChecked = false;
  m_changerSaid.clear();
  showProblems();
  // No timeChanged: there is nothing to draw.
  m_time = 0.0;
  showTime();
  setReadout(cam::PlayerReadout{});
  setRemaining(QString(), {});
  setFeedScale({});
  setStockToModel(QString());
  setWorst(false, false);
  showCompare(false);
}

void CamPlayerDock::setProblems(const std::vector<cam::PlayerProblem>& problems, bool checked, bool fixtures,
                                const QString& changer) {
  m_problems = problems;
  m_problemsChecked = checked;
  m_fixturesChecked = fixtures;
  m_changerSaid = changer;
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
  if (on.isEmpty() && m_problemsChecked && m_problems.empty()) {
    // All clear (S6-4): what was checked, in green.
    m_problem->setStyleSheet(QStringLiteral("color: %1;").arg(themeColor(ColorRole::SuccessText, palette()).name()));
    QString clear = tr("✓ No problems: no cut into the part, no rapid into the stock, the holder and spindle clear "
                       "of it, within the machine's limits.");
    if (m_fixturesChecked) {
      clear += QLatin1Char(' ') + tr("The whole tool is clear of the fixtures.");
    }
    if (!m_changerSaid.isEmpty()) {
      clear += QLatin1Char(' ') + m_changerSaid;
    }
    m_problem->setText(clear);
    m_problem->setVisible(true);
    return;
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
  if (!readout.work.isEmpty()) { // not when cleared: no program, no unit
    m_work->setToolTip(tr("The tool tip in the work coordinates (%1)").arg(readout.unit));
  }
  m_machine->setToolTip(m_timeline.turning ? tr("Not shown yet for lathe setups")
                        : m_timeline.machineOrigin
                            ? tr("The tool tip in the machine's coordinates (%1)").arg(readout.unit)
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

void CamPlayerDock::setComparison(const QString& text, const QList<std::pair<QColor, QString>>& legend) {
  m_remaining->setText(text);
  m_remaining->setVisible(!text.isEmpty());
  if (text.isEmpty() || legend.isEmpty()) {
    m_legend->hide();
    return;
  }
  QStringList swatches;
  for (const auto& [color, label] : legend) {
    swatches.append(QStringLiteral("<span style=\"color:%1\">■</span> %2").arg(color.name(), label.toHtmlEscaped()));
  }
  m_legend->setText(swatches.join(QStringLiteral("&nbsp;&nbsp; ")));
  m_legend->show();
}

void CamPlayerDock::setFeedScale(const QList<std::pair<QColor, QString>>& scale) {
  m_feedScale->setText(cam::feedScaleHtml(tr("Feed"), scale));
  m_feedScale->setVisible(!scale.isEmpty());
}

void CamPlayerDock::setStockWords(const QString& text) {
  m_remaining->setText(text);
  m_remaining->setVisible(!text.isEmpty());
}

void CamPlayerDock::showCompare(bool shown) { m_compare->setVisible(shown); }

CamPlayerDock::Section CamPlayerDock::section() const {
  Section section;
  section.on = m_sectionOn->isChecked() && m_section->isVisible();
  section.axis = std::clamp(m_sectionAxis->currentIndex(), 0, 2);
  section.at = m_sectionAt->millimetres();
  section.flipped = m_sectionFlip->isChecked();
  return section;
}

void CamPlayerDock::showSection(bool shown) {
  m_section->setVisible(shown);
}

void CamPlayerDock::setSectionRange(const std::array<double, 3>& low, const std::array<double, 3>& high) {
  m_sectionLow = low;
  m_sectionHigh = high;
  const std::size_t k = static_cast<std::size_t>(std::clamp(m_sectionAxis->currentIndex(), 0, 2));
  placeSection((low[k] + high[k]) / 2.0);
}

void CamPlayerDock::placeSection(double at) {
  const std::size_t k = static_cast<std::size_t>(std::clamp(m_sectionAxis->currentIndex(), 0, 2));
  const double low = std::min(m_sectionLow[k], m_sectionHigh[k]);
  const double high = std::max(m_sectionLow[k], m_sectionHigh[k]);
  const QSignalBlocker boxQuiet(m_sectionAt);
  const QSignalBlocker sliderQuiet(m_sectionSlider);
  const double placed = std::clamp(at, low, high);
  m_sectionAt->setMillimetreRange(low, high);
  m_sectionAt->setMillimetres(placed);
  m_sectionSlider->setValue(high > low ? static_cast<int>(std::lround((placed - low) / (high - low) * 1000.0)) : 0);
}

void CamPlayerDock::setSectionReading(const QString& text) { m_sectionValue->setText(text); }

void CamPlayerDock::setLengthUnit(const QString& unit) {
  m_lengthUnit = unit;
  for (cam::CamLengthBox* box : {m_leftover, m_tolerance, m_sectionAt}) {
    box->setUnit(unit);
  }
  m_stockNormal->setToolTip(tr("Down to %1 apart, at most a million points").arg(lengthToRead(0.05, unit)));
  m_stockFine->setToolTip(
      tr("Down to %1 apart, at most four million points: needs more memory").arg(lengthToRead(0.02, unit)));
}

void CamPlayerDock::setLeftover(double leftover, bool agreed) {
  {
    const QSignalBlocker blocker(m_leftover);
    m_leftover->setMillimetres(leftover);
  }
  m_leftoverNote->setText(agreed ? tr("(the operations' Stock to Leave)")
                                 : tr("(the operations leave different stock: type what you expect)"));
}

double CamPlayerDock::leftover() const { return m_leftover->millimetres(); }

bool CamPlayerDock::stockToModel() const { return m_stockToModel->isChecked() && m_compare->isVisible(); }

void CamPlayerDock::setStockToModel(const QString& text) { m_stockToModelValue->setText(text); }

void CamPlayerDock::setWorst(bool left, bool gouge) {
  m_frameLeft->setEnabled(left);
  m_frameGouge->setEnabled(gouge);
}

double CamPlayerDock::tolerance() const { return m_tolerance->millimetres(); }

CamPlayerDock::StockColour CamPlayerDock::stockColour() {
  const int value =
      QSettings().value(QStringLiteral("camPlayer/stockColour"), static_cast<int>(StockColour::Comparison)).toInt();
  if (value == static_cast<int>(StockColour::Thickness) || value == static_cast<int>(StockColour::Plain)) {
    return static_cast<StockColour>(value);
  }
  return StockColour::Comparison;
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
  m_clock.start();
  m_timer.start();
  showPlaying();
}

void CamPlayerDock::showPlaying() {
  // The arrow and the bars of the live view's Resume and Pause.
  m_play->setIcon(themeIcon(playing() ? QStringLiteral("render-pause") : QStringLiteral("render-resume")));
  m_play->setText(playing() ? tr("Pause") : tr("Play"));
}

void CamPlayerDock::stop() {
  m_timer.stop();
  if (m_play != nullptr) {
    showPlaying();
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
      qInfo().noquote() << QStringLiteral("CAM player stopped at a problem: %1")
                               .arg(logname::text(withPlainSpaces(p->message)));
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
  return {m_showTool->isChecked(), m_showHolder->isChecked(), m_seeThrough->isChecked(), m_point->isChecked(),
          m_showTable->isChecked(),
          m_showFixtures->isChecked(),
          m_seeThroughFixtures->isChecked(),
          m_colorByFeed->isChecked()};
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
