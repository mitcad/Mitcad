// SPDX-License-Identifier: MIT
// Test Flight's panel (FlightDock.hpp).
#include "FlightDock.hpp"

#include <cmath>

#include <QButtonGroup>
#include <QCheckBox>
#include <QCloseEvent>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QFont>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QSettings>
#include <QSignalBlocker>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/NoteRow.hpp"
#include "../mcp/LogNames.hpp"
#include "ExperimentalNotice.hpp"
#include "FlightMath.hpp"
#include "FlowScene.hpp"
#include "FlowStudy.hpp"

namespace mitcad {
namespace {

const QString kViewSetting = QStringLiteral("testFlight/groundView");
const QString kKeysSetting = QStringLiteral("testFlight/upArrowRaises");
// The start's largest values, the model's (m, m/s).
constexpr double kHighest = 1000.0;
constexpr double kFastest = 100.0;
constexpr double kMostWind = 20.0;

// A key's name as the system writes it.
QString keyName(Qt::Key key) { return QKeySequence(key).toString(QKeySequence::NativeText); }

// A start value with its unit; a pasted text may have the unit too, after an
// ordinary or a nonbreaking space.
class StartField : public QDoubleSpinBox {
public:
  QValidator::State validate(QString& text, int& pos) const override {
    simulate::joinTypedUnit(text, suffix());
    return QDoubleSpinBox::validate(text, pos);
  }
};

QLabel* readout(const char* name, const QString& tip, int width) {
  auto* label = new QLabel;
  label->setObjectName(QString::fromLatin1(name));
  label->setTextFormat(Qt::PlainText);
  label->setToolTip(tip);
  label->setMinimumWidth(label->fontMetrics().averageCharWidth() * width);
  return label;
}

} // namespace

FlightDock::FlightDock(QWidget* parent) : QDockWidget(tr("Test Flight"), parent) {
  setObjectName(QStringLiteral("testFlightDock"));
  setFeatures(QDockWidget::DockWidgetClosable | QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  setAllowedAreas(Qt::BottomDockWidgetArea | Qt::TopDockWidgetArea);
  auto* body = new QWidget;
  auto* layout = new QVBoxLayout(body);
  layout->setContentsMargins(6, 4, 6, 4);
  layout->setSpacing(4);

  // How it starts.
  auto* starts = new QHBoxLayout;
  starts->setSpacing(6);
  const auto labeled = [starts](const QString& text, QWidget* field) {
    auto* label = new QLabel(text);
    label->setBuddy(field);
    starts->addWidget(label);
    starts->addWidget(field);
  };
  const auto number = [this](const char* name, const QString& accessible, const QString& tip) {
    auto* field = new StartField;
    field->setObjectName(QString::fromLatin1(name));
    field->setAccessibleName(accessible);
    field->setToolTip(tip);
    field->setDecimals(1);
    // A value counts once it is typed in full.
    field->setKeyboardTracking(false);
    connect(field, &QDoubleSpinBox::valueChanged, this, [this] { emit startChanged(); });
    return field;
  };
  m_height = number("testFlightHeight", tr("Start height"), tr("How high over the ground the flight starts"));
  m_speed = number("testFlightSpeed", tr("Start speed"),
                   tr("The speed through the air at the start; Balanced: the speed it flies at hands off"));
  m_speed->setSpecialValueText(tr("Balanced"));
  m_wind = number("testFlightWind", tr("Wind"), tr("The wind 2\u00a0m over the ground; it grows with the height"));
  labeled(tr("Height"), m_height);
  labeled(tr("Speed"), m_speed);
  labeled(tr("Wind"), m_wind);
  m_windFrom = new QComboBox;
  m_windFrom->setObjectName(QStringLiteral("testFlightWindFrom"));
  m_windFrom->setAccessibleName(tr("Wind direction"));
  m_windFrom->setToolTip(tr("Where the wind comes from, seen along the start"));
  m_windFrom->addItem(tr("From ahead"), 0.0);
  m_windFrom->addItem(tr("From the right"), 90.0);
  m_windFrom->addItem(tr("From behind"), 180.0);
  m_windFrom->addItem(tr("From the left"), 270.0);
  starts->addWidget(m_windFrom);
  m_propeller = new QComboBox;
  m_propeller->setObjectName(QStringLiteral("testFlightPropeller"));
  m_propeller->setAccessibleName(tr("Propeller"));
  m_propeller->setToolTip(tr("The solved propeller study whose propeller pulls the aircraft"));
  labeled(tr("Propeller"), m_propeller);
  connect(m_windFrom, &QComboBox::activated, this, [this] { emit startChanged(); });
  connect(m_propeller, &QComboBox::activated, this, [this] { emit startChanged(); });
  starts->addStretch(1);
  layout->addLayout(starts);
  // New Study's warning, about an aircraft: the same box, shown each time.
  auto* experimental = new NoteRow;
  experimental->setObjectName(QStringLiteral("testFlightExperimental"));
  experimental->setNote(QString(), {}, {}, false, simulate::experimentalAircraftText(), NoticeLevel::Warning);
  layout->addWidget(experimental);

  // The flight.
  auto* row = new QHBoxLayout;
  row->setSpacing(6);
  const auto button = [](const char* name, const QString& text, const QString& tip) {
    auto* made = new QToolButton;
    made->setObjectName(QString::fromLatin1(name));
    made->setText(text);
    made->setToolTip(tip);
    // A click leaves the keyboard with the 3D view, which flies.
    made->setFocusPolicy(Qt::TabFocus);
    return made;
  };
  //: %1 a key's name, such as Space.
  m_play = button("testFlightPlay", tr("Play"), tr("Flies on, or pauses the flight (%1)").arg(keyName(Qt::Key_Space)));
  m_play->setMinimumWidth(m_play->fontMetrics().averageCharWidth() * 10);
  m_reset = button("testFlightReset", tr("Reset"), tr("Back to the start"));
  row->addWidget(m_play);
  row->addWidget(m_reset);
  auto* viewLabel = new QLabel(tr("View"));
  row->addWidget(viewLabel);
  m_chase = button("testFlightChase", tr("Chase"), tr("Seen from behind the aircraft"));
  m_ground = button("testFlightGround", tr("Ground"), tr("Seen by a pilot who stands on the ground"));
  auto* views = new QButtonGroup(this);
  views->setExclusive(true);
  for (QToolButton* choice : {m_chase, m_ground}) {
    choice->setCheckable(true);
    views->addButton(choice);
    row->addWidget(choice);
  }
  const QSettings settings;
  (settings.value(kViewSetting, false).toBool() ? m_ground : m_chase)->setChecked(true);
  m_reversed = new QCheckBox(tr("Up Arrow Raises the Nose"));
  m_reversed->setObjectName(QStringLiteral("testFlightReversed"));
  m_reversed->setToolTip(tr("Off: the down arrow raises it, as a stick pulled back does"));
  m_reversed->setFocusPolicy(Qt::TabFocus);
  m_reversed->setChecked(settings.value(kKeysSetting, false).toBool());
  row->addWidget(m_reversed);
  row->addStretch(1);
  m_speedNow = readout("testFlightSpeedNow", tr("The speed through the air"), 15);
  m_heightNow = readout("testFlightHeightNow", tr("The height over the ground"), 15);
  m_angleNow = readout("testFlightAngleNow", tr("The angle between the wing's direction and the air"), 24);
  m_throttleNow = readout("testFlightThrottleNow", tr("The share of the propeller study's rotation speed"), 15);
  m_stalled = readout("testFlightStalled", tr("Shown while the air has let go of a part of the wing or tail"), 9);
  QFont bold = m_stalled->font();
  bold.setBold(true);
  m_stalled->setFont(bold);
  for (QLabel* label : {m_speedNow, m_heightNow, m_angleNow, m_throttleNow, m_stalled}) {
    row->addWidget(label);
  }
  //: %1 a key's name, such as Esc.
  QToolButton* done =
      button("testFlightClose", tr("Close"), tr("Ends the flight (%1)").arg(keyName(Qt::Key_Escape)));
  row->addWidget(done);
  layout->addLayout(row);

  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("testFlightMessage"));
  m_message->setTextFormat(Qt::PlainText);
  m_message->setWordWrap(true);
  m_message->setFont(bold);
  m_message->hide();
  layout->addWidget(m_message);
  m_keys = new QLabel;
  m_keys->setObjectName(QStringLiteral("testFlightKeys"));
  m_keys->setTextFormat(Qt::PlainText);
  m_keys->setWordWrap(true);
  layout->addWidget(m_keys);
  setWidget(body);
  showKeys();

  connect(m_play, &QToolButton::clicked, this, [this] { emit playToggled(); });
  connect(m_reset, &QToolButton::clicked, this, [this] { emit resetRequested(); });
  connect(done, &QToolButton::clicked, this, [this] { close(); });
  connect(m_ground, &QToolButton::toggled, this, [this](bool on) {
    QSettings().setValue(kViewSetting, on);
    emit viewChanged();
  });
  connect(m_reversed, &QCheckBox::toggled, this, [this](bool on) {
    QSettings().setValue(kKeysSetting, on);
    showKeys();
    emit keysChanged();
  });
}

void FlightDock::setFlight(const QString& study, const Start& start, const QStringList& propellers,
                           const simulate::Units& units) {
  m_units = units;
  setWindowTitle(tr("Test Flight: %1").arg(study));
  const simulate::QuantityUnit speed = simulate::flowUnit(QStringLiteral("m/s"), units);
  const simulate::QuantityUnit length = simulate::flowUnit(QStringLiteral("m"), units);
  const auto put = [](QDoubleSpinBox* field, const simulate::QuantityUnit& unit, double least, double most,
                      double value) {
    const QSignalBlocker block(field);
    field->setSuffix(simulate::withUnit(QString(), unit.name));
    field->setRange(simulate::toShown(least, unit), simulate::toShown(most, unit));
    field->setValue(simulate::toShown(value, unit));
  };
  put(m_height, length, 0.5, kHighest, start.height);
  put(m_speed, speed, 0.0, kFastest, start.speed);
  put(m_wind, speed, 0.0, kMostWind, start.wind);
  {
    const QSignalBlocker block(m_windFrom);
    // A direction between the four, set by a command, is kept as its own.
    while (m_windFrom->count() > 4) {
      m_windFrom->removeItem(4);
    }
    int index = -1;
    for (int i = 0; i < m_windFrom->count(); ++i) {
      if (std::abs(m_windFrom->itemData(i).toDouble() - start.windFrom) < 0.05) {
        index = i;
      }
    }
    if (index < 0) {
      m_windFrom->addItem(tr("From %1°").arg(QString::number(start.windFrom, 'f', 0)), start.windFrom);
      index = m_windFrom->count() - 1;
    }
    m_windFrom->setCurrentIndex(index);
  }
  {
    const QSignalBlocker block(m_propeller);
    m_propeller->clear();
    m_propeller->addItem(tr("None"), QString());
    for (const QString& name : propellers) {
      m_propeller->addItem(name, name);
    }
    int index = m_propeller->findData(start.propeller);
    if (index < 0) {
      // Its study is not solved or gone: the flight says so in words.
      m_propeller->addItem(start.propeller, start.propeller);
      index = m_propeller->count() - 1;
    }
    m_propeller->setCurrentIndex(index);
    m_propeller->setEnabled(m_propeller->count() > 1);
  }
}

FlightDock::Start FlightDock::start() const {
  const simulate::QuantityUnit speed = simulate::flowUnit(QStringLiteral("m/s"), m_units);
  const simulate::QuantityUnit length = simulate::flowUnit(QStringLiteral("m"), m_units);
  Start start;
  start.height = simulate::toModel(m_height->value(), length);
  start.speed = simulate::toModel(m_speed->value(), speed);
  start.wind = simulate::toModel(m_wind->value(), speed);
  start.windFrom = m_windFrom->currentData().toDouble();
  start.propeller = m_propeller->currentData().toString();
  return start;
}

FlightDock::View FlightDock::view() const { return m_ground->isChecked() ? View::Ground : View::Chase; }

bool FlightDock::upArrowRaises() const { return m_reversed->isChecked(); }

void FlightDock::setPlaying(bool playing, bool over) {
  m_play->setText(playing ? tr("Pause") : tr("Play"));
  m_play->setEnabled(!over);
}

void FlightDock::setReadout(double speed, double height, double angle, double stalled) {
  m_speedNow->setText(tr("Speed %1").arg(simulate::flightSpeedText(speed, m_units)));
  m_heightNow->setText(tr("Height %1").arg(simulate::flightHeightText(height, m_units)));
  m_angleNow->setText(tr("Angle of attack %1").arg(simulate::flightAngleText(angle)));
  m_stalled->setText(simulate::flightStallText(stalled));
}

void FlightDock::setThrottle(double share) {
  m_throttleNow->setVisible(share >= 0.0);
  if (share >= 0.0) {
    m_throttleNow->setText(simulate::flightThrottleText(share));
  }
  showKeys();
}

void FlightDock::setGamepad(bool connected, const QString& name) {
  m_gamepad = connected;
  m_gamepadName = name;
  showKeys();
}

void FlightDock::setMessage(const QString& text) {
  m_message->setText(text);
  m_message->setVisible(!text.isEmpty());
  if (text != m_loggedMessage) {
    m_loggedMessage = text;
    qInfo().noquote() << QStringLiteral("Test flight message: %1")
                             .arg(text.isEmpty() ? QStringLiteral("none") : logname::text(simulate::loggedText(text)));
  }
}

void FlightDock::showKeys() {
  QStringList keys;
  keys << (m_reversed->isChecked() ? tr("Up arrow: nose up") : tr("Down arrow: nose up"))
       << tr("Left and right arrows: roll") << tr("A and D: rudder");
  if (!m_throttleNow->isHidden()) {
    keys << tr("W and S: throttle");
  }
  //: %1 a key's name, such as Space.
  keys << tr("%1: play or pause").arg(keyName(Qt::Key_Space));
  //: %1 a key's name, such as Esc.
  keys << tr("%1: close").arg(keyName(Qt::Key_Escape));
  QString text = keys.join(QStringLiteral("; "));
  if (m_gamepad) {
    const QStringList sticks{tr("Right stick: nose and roll"),
                             m_throttleNow->isHidden() ? tr("Left stick: rudder")
                                                       : tr("Left stick: rudder and throttle"),
                             tr("Start: play or pause")};
    text += QLatin1Char('\n') + tr("Gamepad: %1").arg(m_gamepadName.isEmpty() ? tr("Unnamed") : m_gamepadName) +
            QStringLiteral("; ") + sticks.join(QStringLiteral("; "));
  }
  m_keys->setText(text);
}

bool FlightDock::event(QEvent* event) {
  // Escape is the panel's while it has the focus, before the window's.
  if (event->type() == QEvent::ShortcutOverride && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  return QDockWidget::event(event);
}

void FlightDock::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Escape) {
    close();
    return;
  }
  QDockWidget::keyPressEvent(event);
}

void FlightDock::closeEvent(QCloseEvent* event) {
  QDockWidget::closeEvent(event);
  emit closed();
}

} // namespace mitcad
