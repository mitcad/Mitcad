// SPDX-License-Identifier: MIT
#pragma once

#include "Navigation.hpp"
#include "../framework/PreferencesPageLayout.hpp"
#include "../framework/PreferencesRowLayout.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/PrecisionTouchpad.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <utility>
#include <vector>

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDebug>
#include <QFormLayout>
#include <QGridLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QResizeEvent>
#include <QShowEvent>
#include <QSize>
#include <QSignalBlocker>
#include <QStringList>
#include <QSlider>
#include <QSpinBox>
#include <QTabWidget>
#include <QTableWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QWidget>

namespace mitcad {

inline QString navigationActionText(NavigationAction action) {
  switch (action) {
  case NavigationAction::Orbit: return QObject::tr("Orbit");
  case NavigationAction::Pan: return QObject::tr("Pan");
  case NavigationAction::Zoom: return QObject::tr("Zoom");
  case NavigationAction::None: return QObject::tr("None");
  }
  return {};
}

inline QString navigationInputText(const NavigationBinding& binding) {
  QStringList keys;
  if (binding.f4) keys << QStringLiteral("F4");
  if (binding.modifiers.testFlag(Qt::ShiftModifier)) keys << QStringLiteral("Shift");
#ifdef Q_OS_MACOS
  if (binding.modifiers.testFlag(Qt::ControlModifier)) keys << QStringLiteral("Command");
  if (binding.modifiers.testFlag(Qt::AltModifier)) keys << QStringLiteral("Option");
#else
  if (binding.modifiers.testFlag(Qt::ControlModifier)) keys << QStringLiteral("Ctrl");
  if (binding.modifiers.testFlag(Qt::AltModifier)) keys << QStringLiteral("Alt");
#endif
  switch (binding.input) {
  case NavigationInput::LeftButton: keys << QObject::tr("Left drag"); break;
  case NavigationInput::MiddleButton: keys << QObject::tr("Middle drag"); break;
  case NavigationInput::RightButton: keys << QObject::tr("Right drag"); break;
  case NavigationInput::TrackpadScroll: keys << QObject::tr("Two-finger scroll"); break;
  // With every button up: a mouse, or one finger on a trackpad (mitcad#2784).
  case NavigationInput::PointerMove: keys << QObject::tr("Pointer move"); break;
  // The middle and the right button together (mitcad#3138).
  case NavigationInput::MiddleRightButtons: keys << QObject::tr("Middle + right drag"); break;
  case NavigationInput::MiddleRightTap: keys << QObject::tr("Middle drag after a right tap"); break;
  // Three fingers slid on a trackpad (mitcad#3398).
  case NavigationInput::ThreeFingerScroll: keys << QObject::tr("Three-finger scroll"); break;
  // The left and the right button together (mitcad#3864).
  case NavigationInput::LeftRightButtons: keys << QObject::tr("Left + right drag"); break;
  }
  return keys.join(QStringLiteral(" + "));
}

// A named preset's tooltip (mitcad#3138): what its buttons do, in one line,
// and what of the program's left-button navigation it leaves out or takes
// another way.
inline QString navigationPresetTip(NavigationPreset preset) {
  switch (preset) {
  case NavigationPreset::Sw:
    return QObject::tr("Middle orbits, Ctrl + middle pans, Shift + middle zooms; a middle click sets the orbit center");
  case NavigationPreset::I:
    return QObject::tr("Middle pans, Shift + middle or F4 + left orbits; F2 and F3 + left are left out");
  case NavigationPreset::F:
    return QObject::tr("Middle pans, Shift + middle orbits, Ctrl + Shift + middle zooms; middle double-click fits");
  case NavigationPreset::Fc:
    return QObject::tr("Middle pans; middle + right, not left, orbits; the wheel zooms; middle click centers the view");
  case NavigationPreset::Bl:
    return QObject::tr("Middle orbits, Shift + middle pans, Ctrl + middle zooms");
  case NavigationPreset::Ca:
    return QObject::tr("Middle pans; middle + right, not left, orbits; a right tap, then drag, zooms; middle click "
                       "centers");
  case NavigationPreset::None:
    break;
  }
  return {};
}

// A named preset's entry in the Mouse mapping and Start from lists
// (mitcad#3610, GitHub mitcad/Mitcad#1209): its abbreviation and its pan,
// orbit and zoom in a few words, so that a preset is recognized by
// keyboard as well as by its tooltip; the keys as the table names them. A
// key alone goes with the middle drag, as in the Move without a click
// scheme's name; the wheel zooms in every preset and is not named.
inline QString navigationPresetChoiceText(const NavigationPresetSpec& spec) {
  QString text;
  switch (spec.preset) {
  case NavigationPreset::Sw: text = QObject::tr("SW (middle orbits, Ctrl pans, Shift zooms)"); break;
  case NavigationPreset::I: text = QObject::tr("I (middle pans, Shift orbits, F4 + left orbits)"); break;
  case NavigationPreset::F: text = QObject::tr("F (middle pans, Shift orbits, Ctrl + Shift zooms)"); break;
  case NavigationPreset::Fc: text = QObject::tr("FC (middle pans, middle + right orbits)"); break;
  case NavigationPreset::Bl: text = QObject::tr("BL (middle orbits, Shift pans, Ctrl zooms)"); break;
  case NavigationPreset::Ca: text = QObject::tr("CA (middle pans, middle + right orbits, right tap zooms)"); break;
  case NavigationPreset::None: text = QLatin1String(spec.label); break;
  }
#ifdef Q_OS_MACOS
  text.replace(QStringLiteral("Ctrl"), QStringLiteral("Command"));
#endif
  return text;
}

// The guide's Orbit line (mitcad#5956): the orbit style, Free and
// Turntable by how they turn.
inline QString navigationGuideOrbitText(OrbitStyle style) {
  switch (style) {
  case OrbitStyle::Turntable: return QObject::tr("Orbit: turn with Z upright");
  case OrbitStyle::TrackballClassic: return QObject::tr("Orbit: Trackball Classic");
  case OrbitStyle::Trackball: return QObject::tr("Orbit: Trackball");
  case OrbitStyle::RoundedArcball: return QObject::tr("Orbit: Rounded Arcball");
  case OrbitStyle::Free: break;
  }
  return QObject::tr("Orbit: turn around the design");
}

// Pure artwork shared by the Qt guide and its native AppKit image view.
// The caller supplies font, palette and logical size; no QWidget is drawn.
inline void paintNavigationGuide(QPainter& p, const QSizeF& size, const NavigationSettings& settings,
                                 const QPalette& colors, const QFont& font) {
  p.save();
  p.setFont(font);
  p.setRenderHint(QPainter::Antialiasing);
  p.setPen(QPen(colors.color(QPalette::Text), 1.5));
  const double half = size.width() / 2.0;
  p.drawRoundedRect(QRectF(8, 9, 55, 76), 23, 23);
  p.drawLine(QPointF(35, 10), QPointF(35, 41));
  p.drawLine(QPointF(9, 42), QPointF(62, 42));
  p.drawRoundedRect(QRectF(31, 19, 8, 18), 3, 3);
  const auto bindings = settings.scheme == NavigationScheme::Custom
                            ? settings.customBindings : navigationBindings(settings.scheme);
  QStringList mouse, scroll;
  QString pointerMove;
  // The three-finger slide (mitcad#3398) only where it reaches the view
  // (on Windows from a precision touchpad, mitcad#3624).
  const bool threeFingers = currentThreeFingerScrollOffer() == ThreeFingerOffer::Offered;
  // A primary mapping for each physical input fits the drawing at every
  // scale. The scrollable table below always lists every modifier binding.
  // The left and the right button together (mitcad#3864) come after the
  // single buttons, unassigned unless a Custom table sets them.
  for (const auto input : {NavigationInput::LeftButton, NavigationInput::MiddleButton,
                           NavigationInput::RightButton, NavigationInput::LeftRightButtons,
                           NavigationInput::MiddleRightButtons,
                           NavigationInput::MiddleRightTap, NavigationInput::TrackpadScroll,
                           NavigationInput::ThreeFingerScroll, NavigationInput::PointerMove}) {
    if (input == NavigationInput::ThreeFingerScroll && !threeFingers) continue;
    const NavigationBinding* primary = nullptr;
    for (const auto& binding : bindings) {
      if (binding.input != input || binding.action == NavigationAction::None || !navigationBindingAllowed(binding)) continue;
      if (primary == nullptr || (binding.modifiers == Qt::NoModifier && !binding.f4)) primary = &binding;
      if (binding.modifiers == Qt::NoModifier && !binding.f4) break;
    }
    if (primary != nullptr) {
      const QString text = navigationInputText(*primary) + QStringLiteral(": ") + navigationActionText(primary->action);
      if (input == NavigationInput::PointerMove) {
        pointerMove = text;
      } else {
        (input == NavigationInput::TrackpadScroll || input == NavigationInput::ThreeFingerScroll ? scroll : mouse)
            << text;
      }
    }
  }
  // A pointer move's gesture (mitcad#2784) takes the hint's line, so that
  // the lines still end above the actions' artwork.
  scroll << QObject::tr("Pinch: Zoom")
         << (pointerMove.isEmpty() ? QObject::tr("Modifiers: see bindings below") : pointerMove);
  // Three lines end above the actions' artwork; the table lists the rest
  // (a Custom table with the middle and right button's rows too, mitcad#3138).
  while (mouse.size() > 3) {
    mouse.removeLast();
  }
  // So do the trackpad's: a bound three-finger slide (mitcad#3398) takes
  // the last one.
  while (scroll.size() > 3) {
    scroll.removeLast();
  }
  QFont smaller = p.font();
  smaller.setPointSizeF(std::max(8.0 * uiTextScale(), smaller.pointSizeF() - 1.0));
  p.setFont(smaller);
  const auto drawBindings = [&p](double x, double width, const QStringList& labels) {
    const int available = std::max(1, int(width));
    for (int row = 0; row < labels.size(); ++row) {
      p.drawText(QRectF(x, 8 + row * 24, available, 24), Qt::AlignLeft | Qt::AlignVCenter,
                 p.fontMetrics().elidedText(labels[row], Qt::ElideMiddle, available));
    }
  };
  drawBindings(74, half - 78, mouse.isEmpty() ? QStringList{QObject::tr("Mouse wheel: Zoom")} : mouse);
  p.drawRoundedRect(QRectF(half + 5, 15, 62, 58), 7, 7);
  p.drawLine(QPointF(half + 29, 30), QPointF(half + 29, 53));
  p.drawLine(QPointF(half + 43, 30), QPointF(half + 43, 53));
  drawBindings(half + 78, half - 82, scroll);
  // Orbit: an arc around the model; Pan: parallel arrows; Zoom: toward it.
  const double step = size.width() / 3.0;
  const QColor accent = colors.color(QPalette::Highlight);
  for (int i = 0; i != 3; ++i) {
    const double x = i * step + 18;
    p.setPen(QPen(accent, 1.8));
    p.drawRect(QRectF(x + 11, 108, 17, 17));
    if (i == 0) {
      p.drawArc(QRectF(x, 98, 39, 36), 20 * 16, 285 * 16);
      p.drawLine(QPointF(x + 36, 105), QPointF(x + 37, 99));
      p.drawLine(QPointF(x + 37, 99), QPointF(x + 31, 101));
      if (settings.constrainedOrbit()) {
        p.drawLine(QPointF(x + 20, 119), QPointF(x + 20, 98));
        p.drawLine(QPointF(x + 20, 98), QPointF(x + 17, 103));
        p.drawLine(QPointF(x + 20, 98), QPointF(x + 23, 103));
        p.drawText(QPointF(x + 25, 104), QStringLiteral("Z"));
      }
    } else if (i == 1) {
      p.drawLine(QPointF(x, 102), QPointF(x + 38, 102));
      p.drawLine(QPointF(x + 38, 102), QPointF(x + 33, 98));
      p.drawLine(QPointF(x + 38, 102), QPointF(x + 33, 106));
    } else {
      p.drawLine(QPointF(x, 101), QPointF(x + 10, 109));
      p.drawLine(QPointF(x + 10, 109), QPointF(x + 4, 108));
      p.drawLine(QPointF(x + 10, 109), QPointF(x + 8, 103));
    }
    p.setPen(colors.color(QPalette::Text));
    const QString text = i == 0   ? navigationGuideOrbitText(settings.orbitStyle)
                         : i == 1 ? QObject::tr("Pan: slide the view")
                                  : QObject::tr("Zoom: closer or farther");
    p.drawText(QRectF(x + 47, 96, step - 66, 42), Qt::AlignLeft | Qt::AlignVCenter | Qt::TextWordWrap, text);
  }
  p.restore();
}

// The Qt presenter paints the shared vector artwork at its device scale.
class NavigationGuide : public QWidget {
public:
  explicit NavigationGuide(QWidget* parent = nullptr) : QWidget(parent) {
    setObjectName(QStringLiteral("navigationVisualGuide"));
    setMinimumHeight(142);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }
  QSize sizeHint() const override { return {560, 142}; }
  const NavigationSettings& navigation() const { return m_settings; }
  quint64 artworkRevision() const { return m_artworkRevision; }
  void setNavigation(const NavigationSettings& settings) {
    m_settings = settings;
    ++m_artworkRevision;
    QStringList labels;
    const auto bindings = settings.scheme == NavigationScheme::Custom
                              ? settings.customBindings : navigationBindings(settings.scheme);
    for (const auto& binding : bindings) {
      if (binding.action != NavigationAction::None && navigationBindingAllowed(binding)) {
        labels << navigationInputText(binding) + QStringLiteral(": ") + navigationActionText(binding.action);
      }
    }
    setAccessibleName(QObject::tr("Mouse and trackpad navigation"));
    setAccessibleDescription(labels.join(QStringLiteral("; ")));
    update();
  }
protected:
  void paintEvent(QPaintEvent*) override {
    QPainter p(this);
    paintNavigationGuide(p, size(), m_settings, palette(), font());
  }
private:
  NavigationSettings m_settings;
  quint64 m_artworkRevision = 0;
};

// The bindings table: it asks for no more than its minimum height, so that
// the page's natural height stays one a low screen shows (mitcad#951), and
// takes what the page has to spare (mitcad#1394).
class NavigationBindingsTable : public QTableWidget {
public:
  static constexpr int kMinimumHeight = 138;
  using QTableWidget::QTableWidget;
  QSize sizeHint() const override { return {QTableWidget::sizeHint().width(), minimumHeight()}; }
};

class NavigationPreferences : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::NavigationPreferences)

public:
  // `buttonCommands`: the commands a 3D mouse's button can run, by id and
  // name (Fit and Home when empty). `gestureCommands`: the commands a mouse
  // gesture's direction can run (mitcad#3225; the button commands when
  // empty).
  NavigationPreferences(const NavigationSettings& settings,
                        const QVector<QPair<NavigationScheme, QString>>& schemes, QWidget* parent = nullptr,
                        const QVector<QPair<QString, QString>>& buttonCommands = {},
                        const QVector<QPair<QString, QString>>& gestureCommands = {})
      : QWidget(parent), m_settings(settings), m_buttonCommands(buttonCommands), m_gestureCommands(gestureCommands) {
    if (m_buttonCommands.isEmpty()) {
      m_buttonCommands = {{QStringLiteral("view.fit"), tr("Fit")}, {QStringLiteral("view.home"), tr("Home")}};
    }
    if (m_gestureCommands.isEmpty()) {
      m_gestureCommands = m_buttonCommands;
    }
    setObjectName(QStringLiteral("navigationPreferences"));
    auto* outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    // The mouse and the trackpad, and the 3D mouse (mitcad#951), on tabs
    // of their own, so that the page keeps a height a low screen shows.
    auto* tabs = new QTabWidget;
    tabs->setObjectName(QStringLiteral("navigationTabs"));
    tabs->setDocumentMode(true);
    outer->addWidget(tabs);
    auto* mousePage = new QWidget;
    auto* layout = new QVBoxLayout(mousePage);
    layout->setContentsMargins(0, 6, 0, 0);
    auto* top = new QFormLayout;
    m_scheme = new QComboBox;
    m_scheme->setObjectName(QStringLiteral("navigationScheme"));
    m_seed = new QComboBox;
    m_seed->setObjectName(QStringLiteral("navigationStartFrom"));
    // The named presets (mitcad#3138) after the schemes, before Custom, by
    // their abbreviations and a summary of their pan, orbit and zoom
    // (mitcad#3610), each with a tooltip of what its buttons do.
    bool presetsAdded = false;
    const auto addPresets = [this, &presetsAdded](bool beforeCustom) {
      presetsAdded = true;
      m_scheme->insertSeparator(m_scheme->count());
      for (const NavigationPresetSpec& spec : kNavigationPresets) {
        QString tip = navigationPresetTip(spec.preset);
#ifdef Q_OS_MACOS
        tip.replace(QStringLiteral("Ctrl"), QStringLiteral("Command")); // as the table names the keys
#endif
        const int choice = kPresetChoice + int(spec.preset);
        const QString text = navigationPresetChoiceText(spec);
        m_scheme->addItem(text, choice);
        m_scheme->setItemData(m_scheme->count() - 1, tip, Qt::ToolTipRole);
        m_seed->addItem(text, choice);
        m_seed->setItemData(m_seed->count() - 1, tip, Qt::ToolTipRole);
      }
      if (beforeCustom) m_scheme->insertSeparator(m_scheme->count());
    };
    for (const auto& entry : schemes) {
      if (entry.first == NavigationScheme::Custom && !presetsAdded) addPresets(true);
      m_scheme->addItem(entry.second, int(entry.first));
      if (entry.first != NavigationScheme::Custom) m_seed->addItem(entry.second, int(entry.first));
    }
    if (!presetsAdded) addPresets(false);
    m_scheme->setCurrentIndex(m_scheme->findData(choiceOf(settings)));
    m_seed->setCurrentIndex(m_seed->findData(settings.scheme == NavigationScheme::Custom
                                                 ? int(NavigationScheme::MiddlePan) : choiceOf(settings)));
    // Mouse mapping (mitcad#3610, GitHub mitcad/Mitcad#1209): the list of
    // ready-made mappings, the named presets among them, and Custom.
    m_scheme->setAccessibleName(tr("Mouse mapping"));
    m_scheme->setToolTip(tr("How the mouse and the trackpad pan, orbit and zoom: a ready-made mapping or Custom"));
    // Middle click accepts (mitcad#4136, GitHub mitcad/Mitcad#1374): beside
    // the mapping, as it is about what the middle button does, so that the
    // page grows no taller (mitcad#1751's limit). Off by default.
    auto* mappingRow = new QHBoxLayout;
    mappingRow->addWidget(m_scheme, 1);
    auto* middleAccepts = new QCheckBox(tr("Middle click accepts"));
    middleAccepts->setObjectName(QStringLiteral("navigationMiddleClickAccepts"));
    middleAccepts->setToolTip(tr("A still middle click in the 3D view is OK in a command and Enter in a sketch tool"));
    middleAccepts->setChecked(m_settings.middleClickAccepts);
    connect(middleAccepts, &QCheckBox::toggled, this, [this](bool value) {
      m_settings.middleClickAccepts = value;
      notify();
    });
    mappingRow->addWidget(middleAccepts);
    auto* mappingLabel = new QLabel(tr("Mouse mapping:"));
    mappingLabel->setBuddy(m_scheme);
    top->addRow(mappingLabel, mappingRow);
    auto* seedRow = new QHBoxLayout;
    seedRow->addWidget(m_seed, 1);
    auto* seed = new QPushButton(tr("Start from"));
    seed->setObjectName(QStringLiteral("navigationSeed"));
    seedRow->addWidget(seed);
    top->addRow(tr("Custom bindings:"), seedRow);
    layout->addLayout(top);
    m_guide = new NavigationGuide;
    layout->addWidget(m_guide);
    m_table = new NavigationBindingsTable;
    m_table->setObjectName(QStringLiteral("navigationBindings"));
    mac::styleListTable(m_table);
    m_table->setColumnCount(2);
    m_table->setHorizontalHeaderLabels({tr("Input"), tr("Action")});
    m_table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
    m_table->horizontalHeader()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
    m_table->verticalHeader()->hide();
    m_table->setSelectionMode(QAbstractItemView::NoSelection);
    // The page's spare height goes to the table (mitcad#1394); the rest of
    // the tab keeps its natural height under it.
    m_table->setMinimumHeight(NavigationBindingsTable::kMinimumHeight);
    m_table->setAccessibleName(tr("Navigation bindings"));
    layout->addWidget(m_table, 1);
    m_table->setToolTip(tr("What each input does in the view; the orientation cube keeps its own gestures"));
    auto* reserved = new QLabel(tr("Left drags that select or move components are reserved."));
    reserved->setObjectName(QStringLiteral("navigationConflicts"));
    reserved->setWordWrap(true);
    layout->addWidget(reserved);
    auto* speeds = new QHBoxLayout;
    auto* mouseSpeeds = new QFormLayout;
    auto* scrollSpeeds = new QFormLayout;
    addSpeed(mouseSpeeds, tr("Orbit speed:"), "navigationOrbitSpeed", &NavigationSettings::orbitSpeed);
    addSpeed(mouseSpeeds, tr("Pan speed:"), "navigationPanSpeed", &NavigationSettings::panSpeed);
    addSpeed(scrollSpeeds, tr("Zoom speed:"), "navigationZoomSpeed", &NavigationSettings::zoomSpeed);
    addSpeed(scrollSpeeds, tr("Trackpad scroll speed:"), "navigationTrackpadSpeed", &NavigationSettings::trackpadSpeed);
    speeds->addLayout(mouseSpeeds);
    speeds->addLayout(scrollSpeeds);
    layout->addLayout(speeds);
    // How far the arrow keys turn the view while it has the keyboard
    // (mitcad#1211).
    auto* turnForm = new QFormLayout;
    auto* turnStep = new QSpinBox;
    turnStep->setObjectName(QStringLiteral("navigationTurnStep"));
    turnStep->setRange(1, 90);
    turnStep->setSuffix(QStringLiteral("°"));
    turnStep->setValue(int(std::lround(sanitizeTurnStep(m_settings.turnStep))));
    turnStep->setToolTip(tr("How far an arrow key turns the 3D view"));
    // What an orbit turns about (mitcad#1791): the model's middle, or the
    // model point under the cursor where the orbit starts.
    auto* orbitCenter = new QComboBox;
    orbitCenter->setObjectName(QStringLiteral("navigationOrbitCenter"));
    orbitCenter->addItem(tr("Model"), int(OrbitCenter::Model));
    orbitCenter->addItem(tr("Cursor"), int(OrbitCenter::Cursor));
    orbitCenter->setCurrentIndex(orbitCenter->findData(int(m_settings.orbitCenter)));
    orbitCenter->setToolTip(tr("What an orbit turns about: the middle of the model, or the model point under the cursor"));
    // The arrow key step and the orbit center, both about turning the view,
    // in one row, so that Preferences still fits a 1366 x 768 screen
    // (mitcad#1751's limit; the orbit center's own row made the Navigation
    // page the tallest).
    auto* turnRow = new QHBoxLayout;
    turnRow->addWidget(turnStep);
    turnRow->addSpacing(12);
    auto* orbitCenterLabel = new QLabel(tr("Orbit center:"));
    orbitCenterLabel->setBuddy(orbitCenter);
    turnRow->addWidget(orbitCenterLabel);
    turnRow->addWidget(orbitCenter);
    // Roll near the edge (mitcad#5006, GitHub mitcad/Mitcad#1650), about
    // the orbit too, beside its center, so that the page grows no taller
    // (mitcad#1751's limit). Off by default.
    auto* edgeRoll = new QCheckBox(tr("Roll near the edge"));
    edgeRoll->setObjectName(QStringLiteral("navigationOrbitEdgeRoll"));
    edgeRoll->setToolTip(tr("An orbit begun in the view's outer fifth rolls it about its center; not with the "
                            "Turntable style"));
    edgeRoll->setChecked(m_settings.orbitEdgeRoll);
    connect(edgeRoll, &QCheckBox::toggled, this, [this](bool value) {
      m_settings.orbitEdgeRoll = value;
      notify();
    });
    turnRow->addSpacing(12);
    turnRow->addWidget(edgeRoll);
    // View › Turntable's speed (mitcad#3249), in the same row: it applies
    // at once, also to a turn that is on.
    auto* turntable = new QSpinBox;
    turntable->setObjectName(QStringLiteral("navigationTurntableSpeed"));
    turntable->setRange(int(kTurntableMinSpeed), int(kTurntableMaxSpeed));
    turntable->setSuffix(tr("°/s"));
    turntable->setValue(int(std::lround(sanitizeTurntableSpeed(m_settings.turntableSpeed))));
    turntable->setToolTip(tr("How fast View › Turntable turns the 3D view, in degrees a second"));
    turnRow->addSpacing(12);
    auto* turntableLabel = new QLabel(tr("Turntable speed:"));
    turntableLabel->setBuddy(turntable);
    turnRow->addWidget(turntableLabel);
    turnRow->addWidget(turntable);
    turnRow->addStretch(1);
    connect(turntable, &QSpinBox::valueChanged, this, [this](int degrees) {
      m_settings.turntableSpeed = degrees;
      notify();
    });
    turnForm->addRow(tr("Arrow key step:"), turnRow);
    layout->addLayout(turnForm);
    connect(turnStep, &QSpinBox::valueChanged, this, [this](int degrees) {
      m_settings.turnStep = degrees;
      notify();
    });
    connect(orbitCenter, &QComboBox::currentIndexChanged, this, [this, orbitCenter] {
      m_settings.orbitCenter = static_cast<OrbitCenter>(orbitCenter->currentData().toInt());
      notify();
    });
    auto* flags = new SettingGridLayout; // fewer columns in a narrow Preferences dialog (mitcad#8166)
    addFlag(flags, 0, 0, tr("Zoom about the cursor"), "navigationZoomToCursor", &NavigationSettings::zoomToCursor,
            tr("Zoom keeps the point under the cursor in place; off, the middle of the view"));
    addFlag(flags, 0, 1, tr("Reverse the zoom direction"), "preferencesReverseZoom", &NavigationSettings::reverseZoom);
    // The orbit style (mitcad#5956, GitHub mitcad/Mitcad#1845) in the cell
    // Constrained orbit (Z stays up) had, which is its Turntable, so that
    // the page grows no taller (mitcad#1751's limit). Free by default.
    auto* orbitStyleRow = new QHBoxLayout;
    auto* orbitStyle = new QComboBox;
    orbitStyle->setObjectName(QStringLiteral("navigationOrbitStyle"));
    for (const OrbitStyle style : kOrbitStyles) {
      orbitStyle->addItem(orbitStyleText(style), int(style));
      orbitStyle->setItemData(orbitStyle->count() - 1, orbitStyleTip(style), Qt::ToolTipRole);
    }
    orbitStyle->setCurrentIndex(std::max(0, orbitStyle->findData(int(m_settings.orbitStyle))));
    // Not naming the 3D mouse: Preferences search for it shows the 3D
    // Mouse tab, not this one (preferences-search.mitcad-ui). The cube's
    // own drag is the user guide's.
    orbitStyle->setToolTip(tr("How a mouse orbit drag and the trackpad's scroll orbit turn the view; Turntable keeps Z upright"));
    connect(orbitStyle, &QComboBox::currentIndexChanged, this, [this, orbitStyle] {
      m_settings.orbitStyle = static_cast<OrbitStyle>(orbitStyle->currentData().toInt());
      notify();
    });
    auto* orbitStyleLabel = new QLabel(tr("Orbit style:"));
    orbitStyleLabel->setBuddy(orbitStyle);
    orbitStyleRow->addWidget(orbitStyleLabel);
    orbitStyleRow->addWidget(orbitStyle);
    orbitStyleRow->addStretch(1);
    flags->addLayout(orbitStyleRow, 1, 0);
    // It smooths the mouse wheel's zoom too (mitcad#3367).
    addFlag(flags, 1, 1, tr("Smooth view transitions"), "navigationAnimate", &NavigationSettings::animate,
            tr("View turns, fits and the mouse wheel's zoom glide instead of jumping"));
    // The two-finger trackpad scroll's directions (mitcad#1873, GitHub
    // mitcad/Mitcad#340), beside Reverse the zoom direction in two more
    // columns, so that the page grows no taller (mitcad#1751's limit).
    addFlag(flags, 0, 2, tr("Reverse horizontal pan"), "navigationReversePanHorizontal",
            &NavigationSettings::reversePanHorizontal,
            tr("A two-finger trackpad scroll pans the view left and right the other way"));
    addFlag(flags, 0, 3, tr("Reverse vertical pan"), "navigationReversePanVertical",
            &NavigationSettings::reversePanVertical,
            tr("A two-finger trackpad scroll pans the view up and down the other way"));
    addFlag(flags, 1, 2, tr("Reverse scroll orbit"), "navigationReverseScrollOrbit",
            &NavigationSettings::reverseScrollOrbit,
            tr("A two-finger trackpad scroll with the orbit key turns the view the other way"));
    // Turning with the orientation cube or straight onto a face fits the
    // view or keeps its zoom (mitcad#2684, GitHub mitcad/Mitcad#794; the
    // cube's edges and corners too since mitcad#3096, GitHub
    // mitcad/Mitcad#945), in the grid's free cell.
    addFlag(flags, 1, 3, tr("Keep zoom on cube turns and face views"), "navigationKeepZoomOnFaces",
            &NavigationSettings::keepZoomOnFaces,
            tr("The cube's faces, edges and corners, the face views and Look At turn the view without fitting it"));
    layout->addLayout(flags);
    m_hint = new QLabel(tr("The wheel and a pinch zoom, rotation rolls, and a two-finger double tap fits."));
    m_hint->setObjectName(QStringLiteral("navigationGuideExplanation"));
    m_hint->setWordWrap(true);
    layout->addWidget(m_hint);
    tabs->addTab(mousePage, tr("Mouse and Trackpad"));
    auto* spacePage = new QWidget;
    m_spacePage = spacePage;
    auto* spaceLayout = new QVBoxLayout(spacePage);
    spaceLayout->setContentsMargins(0, 6, 0, 0);
    addSpaceMouse(spaceLayout);
    spaceLayout->addStretch(1);
    tabs->addTab(spacePage, tr("3D Mouse"));
    // Mouse gestures (mitcad#3225): a tab of their own, so that the page
    // grows no taller.
    auto* gesturePage = new QWidget;
    auto* gestureLayout = new QVBoxLayout(gesturePage);
    gestureLayout->setContentsMargins(0, 6, 0, 0);
    addMouseGestures(gestureLayout);
    gestureLayout->addStretch(1);
    tabs->addTab(gesturePage, tr("Mouse Gestures"));
    // The 3D mouse's presses while the tab is shown in the active window
    // show their buttons' rows (mitcad#2678); the page made last takes
    // them, and gives them up when it goes.
    SpaceMouseStatus& status = spaceMouseStatus();
    status.captureOwner = this;
    status.capturing = [this] { return takesSpaceMouseButtons(); };
    status.capture = [this](int button) { showSpaceMouseButton(button, true); };
    connect(m_scheme, &QComboBox::currentIndexChanged, this, [this] {
      // A scheme by its name, or a named preset: its scheme (mitcad#3138).
      const int choice = m_scheme->currentData().toInt();
      m_settings.scheme = schemeOfChoice(choice);
      m_settings.preset = presetOfChoice(choice);
      if (m_settings.scheme == NavigationScheme::Custom && m_settings.customBindings.isEmpty())
        m_settings.customBindings = navigationBindings(schemeOfChoice(m_seed->currentData().toInt()));
      if (m_settings.scheme != NavigationScheme::Custom) {
        const QSignalBlocker blocker(m_seed);
        m_seed->setCurrentIndex(m_seed->findData(choice));
      }
      rebuildBindings();
      notify();
    });
    connect(seed, &QPushButton::clicked, this, [this] {
      m_settings.customBindings = navigationBindings(schemeOfChoice(m_seed->currentData().toInt()));
      chooseCustom();
      rebuildBindings();
      notify();
    });
    rebuildBindings();
  }
  ~NavigationPreferences() override {
    SpaceMouseStatus& status = spaceMouseStatus();
    if (status.captureOwner == this) {
      status.capturing = nullptr;
      status.capture = nullptr;
      status.captureOwner = nullptr;
    }
  }
  NavigationSettings chosen() const { return m_settings; }
  std::function<void()> changed;
  // The Orbit style list's entries (mitcad#5956) and their tooltips: how a
  // drag turns the view.
  static QString orbitStyleText(OrbitStyle style) {
    switch (style) {
    case OrbitStyle::Free: return tr("Free");
    case OrbitStyle::Turntable: return tr("Turntable (Z stays up)");
    case OrbitStyle::TrackballClassic: return tr("Trackball Classic");
    case OrbitStyle::Trackball: return tr("Trackball");
    case OrbitStyle::RoundedArcball: return tr("Rounded Arcball");
    }
    return {};
  }
  static QString orbitStyleTip(OrbitStyle style) {
    switch (style) {
    case OrbitStyle::Free:
      return tr("The view turns by how far the pointer is from where the drag began; back there, it is as before");
    case OrbitStyle::Turntable: return tr("Left and right turn the view about Z, up and down tilt it; Z stays upright");
    case OrbitStyle::TrackballClassic:
      return tr("Each move turns the view about the screen's horizontal and vertical axes; a circle rolls it");
    case OrbitStyle::Trackball:
      return tr("The model follows the pointer on a ball in the middle of the view; outside the ball it rolls");
    case OrbitStyle::RoundedArcball:
      return tr("The model follows the pointer on a ball in the middle of the view, smoothly past its rim too");
    }
    return {};
  }
  // The 3D mouse's Lock rotation and buttons as changed outside the page
  // (mitcad#1910: Lock Rotation's command, a device's default button): the
  // check box and the button choices show them, without a change of the
  // page's own; a button that got an entry there gets its row
  // (mitcad#2678).
  void followSpaceMouse(const SpaceMouseSettings& live) {
    m_settings.spaceMouse.lockRotation = live.lockRotation;
    m_settings.spaceMouse.buttons = live.buttons;
    m_settings.spaceMouse.noneButtons = live.noneButtons;
    if (auto* lock = findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockRotation"))) {
      const QSignalBlocker blocker(lock);
      lock->setChecked(live.lockRotation);
    }
    if (m_spaceButtons == nullptr) {
      return;
    }
    bool added = false;
    for (int button = 0; button < kSpaceMouseButtonCount; ++button) {
      if (spaceMouseButtonAssigned(live, button) && !hasSpaceMouseRow(button)) {
        insertSpaceMouseRow(button);
        added = true;
      }
    }
    if (added) {
      fitSpaceMouseRows();
      refreshSpaceMouseAddChoice();
    }
    for (int row = 0; row < int(m_buttonRows.size()); ++row) {
      const int button = m_buttonRows[std::size_t(row)];
      if (QTableWidgetItem* label = m_spaceButtons->item(row, 0)) {
        label->setText(spaceMouseButtonText(button)); // the device may have changed
      }
      auto* command = qobject_cast<QComboBox*>(m_spaceButtons->cellWidget(row, 1));
      if (command == nullptr) {
        continue;
      }
      const QSignalBlocker blocker(command);
      const QString bound = live.buttons.value(button);
      if (!bound.isEmpty() && command->findData(bound) < 0) {
        command->addItem(bound, bound); // as the page keeps a command its list does not offer
      }
      command->setCurrentIndex(std::max(0, command->findData(bound)));
    }
  }
  // A 3D mouse button's row (0 the first) shown, added where the tab has
  // none (mitcad#2678), its command choice focused: a press of the button
  // while the tab waits for one (`pressed`, takesSpaceMouseButtons), or
  // Add Button. Adding a row changes no setting; choosing its command
  // does. Logs "Preferences: 3D mouse button <n> added" ("shown" for a row
  // there already; " (pressed)" after it for a press). True when it added
  // the row.
  bool showSpaceMouseButton(int button, bool pressed = false) {
    if (button < 0 || button >= kSpaceMouseButtonCount || m_spaceButtons == nullptr) {
      return false;
    }
    const bool added = !hasSpaceMouseRow(button);
    if (added) {
      insertSpaceMouseRow(button);
      fitSpaceMouseRows();
      refreshSpaceMouseAddChoice();
    }
    const int row = spaceMouseRow(button);
    m_spaceButtons->scrollToItem(m_spaceButtons->item(row, 0));
    if (QWidget* command = m_spaceButtons->cellWidget(row, 1)) {
      command->setFocus(Qt::OtherFocusReason);
    }
    qDebug().noquote() << QStringLiteral("Preferences: 3D mouse button %1 %2%3")
                              .arg(button + 1)
                              .arg(added ? QStringLiteral("added") : QStringLiteral("shown"),
                                   pressed ? QStringLiteral(" (pressed)") : QString());
    return added;
  }
  // Whether the 3D Mouse tab takes the device's button presses now
  // (mitcad#2678): shown, in the active window (the modal Preferences
  // dialog, or the Settings window in front).
  bool takesSpaceMouseButtons() const {
    if (m_spacePage == nullptr || !m_spacePage->isVisible()) {
      return false;
    }
    const QWidget* top = window();
    return top->isActiveWindow() || QApplication::activeModalWidget() == top;
  }
protected:
  void showEvent(QShowEvent* event) override {
    QWidget::showEvent(event);
    // The table's real viewport geometry is available after the page is
    // shown, including when Settings switches to this previously hidden pane.
    QTimer::singleShot(0, m_table, [this] { revealFirstBinding(); });
    logGeometry();
  }
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    logGeometry();
  }
private:
  // Once the layout has settled after a show or a resize (UI tests,
  // mitcad#1394): the bindings table's height and how far the page's last
  // line (the hint) ends above the bottom of the area its window gives the
  // page, with a picture when the tests ask for one.
  void logGeometry() {
    if (m_geometryLogPending) return;
    m_geometryLogPending = true;
    TestSync::singleShot(0, this, [this] {
      m_geometryLogPending = false;
      if (!isVisible() || !m_hint->isVisible()) return;
      logPreferencesPageLayout(this, QStringLiteral("Navigation page: bindings table"), m_table, m_hint,
                               QStringLiteral("navigation"));
    });
  }
  void revealFirstBinding() {
    int firstEditable = -1;
    for (int row = 0; row < m_bindings.size(); ++row) {
      const auto& binding = m_bindings[row];
      if (!navigationBindingAllowed(binding) || m_table->isRowHidden(row)) continue;
      // A Three-finger scroll row the system keeps (mitcad#3624).
      if (auto* editor = m_table->cellWidget(row, 1); editor && !editor->isEnabled()) continue;
      if (firstEditable < 0) firstEditable = row;
      if (binding.action != NavigationAction::None) {
        m_table->scrollToItem(m_table->item(row, 0), QAbstractItemView::PositionAtTop);
        return;
      }
    }
    if (firstEditable >= 0)
      m_table->scrollToItem(m_table->item(firstEditable, 0), QAbstractItemView::PositionAtTop);
  }
  void notify() {
    m_guide->setNavigation(m_settings);
    showMouseGestureKeys(); // the scheme may have taken the right drag (mitcad#3225)
    if (changed) changed();
  }
  // The Mouse Gestures tab (mitcad#3225): the switch, which drag is the
  // gesture in the navigation chosen, and a command per direction laid out
  // as the directions point, the hint in the middle.
  void addMouseGestures(QVBoxLayout* layout) {
    auto* on = new QCheckBox(tr("Run commands with right-drag gestures"));
    on->setObjectName(QStringLiteral("navigationMouseGestures"));
    on->setToolTip(tr("A right drag released in a direction runs its command; a right click still opens the menu"));
    on->setChecked(m_settings.gestures.enabled);
    layout->addWidget(on);
    m_gestureKeys = new QLabel;
    m_gestureKeys->setObjectName(QStringLiteral("navigationMouseGestureKeys"));
    m_gestureKeys->setWordWrap(true);
    layout->addWidget(m_gestureKeys);
    auto* grid = new QGridLayout;
    grid->setHorizontalSpacing(12);
    // Where each direction sits in the 3 x 3 grid, in the directions' order
    // (right, up right, up, up left, left, down left, down, down right).
    static constexpr int kCells[kMouseGestureDirections][2] = {{1, 2}, {0, 2}, {0, 1}, {0, 0},
                                                               {1, 0}, {2, 0}, {2, 1}, {2, 2}};
    for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
      auto* cell = new QVBoxLayout;
      cell->setSpacing(2);
      const QString name = mouseGestureDirectionName(direction);
      auto* label = new QLabel(tr("%1:").arg(name));
      auto* command = new QComboBox;
      command->setObjectName(QStringLiteral("navigationMouseGesture%1").arg(direction));
      command->setAccessibleName(tr("Command of the gesture %1").arg(name));
      command->setMinimumContentsLength(14);
      command->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
      command->addItem(tr("None"), QString());
      for (const auto& entry : m_gestureCommands) {
        command->addItem(entry.second, entry.first);
      }
      const QString bound = m_settings.gestures.command(direction);
      if (!bound.isEmpty() && command->findData(bound) < 0) {
        command->addItem(bound, bound); // a command this list does not offer keeps its binding
      }
      command->setCurrentIndex(std::max(0, command->findData(bound)));
      label->setBuddy(command);
      cell->addWidget(label);
      cell->addWidget(command);
      grid->addLayout(cell, kCells[direction][0], kCells[direction][1]);
      m_gestureCommandBoxes.push_back(command);
      connect(command, &QComboBox::currentIndexChanged, this, [this, direction, command] {
        const QString id = command->currentData().toString();
        if (m_settings.gestures.commands[std::size_t(direction)] == id) return;
        m_settings.gestures.commands[std::size_t(direction)] = id;
        qDebug().noquote() << QStringLiteral("Preferences: mouse gesture %1 runs %2")
                                  .arg(QLatin1String(mouseGestureDirectionId(direction)),
                                       id.isEmpty() ? QStringLiteral("nothing") : id);
        notify();
      });
    }
    auto* middle = new QLabel(tr("Hold the right button, drag toward a direction and release it"));
    middle->setObjectName(QStringLiteral("navigationMouseGestureHint"));
    middle->setWordWrap(true);
    middle->setAlignment(Qt::AlignCenter);
    grid->addWidget(middle, 1, 1);
    for (int column = 0; column < 3; ++column) grid->setColumnStretch(column, 1);
    layout->addLayout(grid);
    connect(on, &QCheckBox::toggled, this, [this](bool value) {
      m_settings.gestures.enabled = value;
      qDebug().noquote() << QStringLiteral("Preferences: mouse gestures %1")
                                .arg(value ? QStringLiteral("on") : QStringLiteral("off"));
      notify();
    });
    showMouseGestureKeys();
  }
  // Which drag is the gesture in the navigation chosen now (mouseGestureKeys
  // as though gestures were on with a direction assigned), and the
  // directions' choices enabled while gestures are on.
  void showMouseGestureKeys() {
    if (m_gestureKeys == nullptr) return;
    NavigationSettings probe = m_settings;
    probe.gestures.enabled = true;
    probe.gestures.commands[0] = QStringLiteral("view.fit");
    const std::optional<Qt::KeyboardModifiers> keys = mouseGestureKeys(probe);
    const auto drag = [](Qt::KeyboardModifiers modifiers) {
      return navigationInputText({NavigationInput::RightButton, modifiers, false, NavigationAction::None});
    };
    QString text;
    if (!keys) {
      text = tr("No gesture in this navigation: %1 and %2 both move the view. Set one of them to None in the "
                "bindings to use gestures.")
                 .arg(drag(Qt::NoModifier), drag(Qt::ControlModifier));
    } else if (*keys == Qt::NoModifier) {
      text = tr("Gesture: %1").arg(drag(*keys));
    } else {
      text = tr("Gesture: %1 (%2 moves the view in this navigation)").arg(drag(*keys), drag(Qt::NoModifier));
    }
    m_gestureKeys->setText(text);
    for (QComboBox* command : m_gestureCommandBoxes) command->setEnabled(m_settings.gestures.enabled);
  }
  // The list's data (mitcad#3138): a scheme by its number, a named preset
  // by kPresetChoice and its number.
  static constexpr int kPresetChoice = 100;
  static int choiceOf(const NavigationSettings& settings) {
    const NavigationPreset preset = navigationPresetInEffect(settings);
    return preset != NavigationPreset::None ? kPresetChoice + int(preset) : int(settings.scheme);
  }
  static NavigationPreset presetOfChoice(int choice) {
    return choice >= kPresetChoice ? static_cast<NavigationPreset>(choice - kPresetChoice) : NavigationPreset::None;
  }
  static NavigationScheme schemeOfChoice(int choice) {
    if (choice >= kPresetChoice) {
      const NavigationPresetSpec* spec = navigationPresetSpec(presetOfChoice(choice));
      return spec != nullptr ? spec->scheme : NavigationScheme::MiddlePan;
    }
    return static_cast<NavigationScheme>(choice);
  }
  void chooseCustom() {
    m_settings.scheme = NavigationScheme::Custom;
    m_settings.preset = NavigationPreset::None;
    const QSignalBlocker blocker(m_scheme);
    m_scheme->setCurrentIndex(m_scheme->findData(int(NavigationScheme::Custom)));
  }
  void rebuildBindings() {
    m_bindings = m_settings.scheme == NavigationScheme::Custom
                     ? m_settings.customBindings : navigationBindings(m_settings.scheme);
    m_table->setRowCount(0);
    m_table->setRowCount(m_bindings.size());
    // The Three-finger scroll row's offer (mitcad#3398, mitcad#3624).
    const ThreeFingerOffer threeFingers = currentThreeFingerScrollOffer();
    for (int row = 0; row < m_bindings.size(); ++row) {
      const auto binding = m_bindings.at(row);
      const bool allowed = navigationBindingAllowed(binding);
      auto* label = new QTableWidgetItem(navigationInputText(binding));
      label->setFlags(Qt::ItemIsEnabled);
      m_table->setItem(row, 0, label);
      auto* action = new QComboBox;
      action->setObjectName(QStringLiteral("navigationBinding%1").arg(row));
      for (const auto value : {NavigationAction::None, NavigationAction::Orbit, NavigationAction::Pan, NavigationAction::Zoom})
        action->addItem(navigationActionText(value), int(value));
      action->setCurrentIndex(action->findData(int(binding.action)));
      action->setEnabled(allowed);
      if (!allowed) {
        label->setText(label->text() + tr(" (reserved)"));
        label->setForeground(palette().color(QPalette::Disabled, QPalette::Text));
        // A pointer move without a key hovers (mitcad#2784).
        action->setToolTip(binding.input == NavigationInput::PointerMove
                               ? tr("Reserved for showing what a click would select")
                               : tr("Reserved for selection and component movement"));
      } else if (binding.input == NavigationInput::PointerMove) {
        action->setToolTip(tr("Moves the view while the keys are held and every pointer button is up"));
      } else if (binding.input == NavigationInput::ThreeFingerScroll &&
                 threeFingers == ThreeFingerOffer::SystemKeepsIt) {
        // Windows' own three-finger swipes are on (mitcad#3624): the system
        // acts on them and the view leaves them, so the row cannot be set.
        action->setEnabled(false);
        label->setText(label->text() + tr(" (used by Windows)"));
        label->setForeground(palette().color(QPalette::Disabled, QPalette::Text));
        action->setToolTip(tr("Windows keeps three-finger swipes on the touchpad for its own gestures"));
      } else if (binding.input == NavigationInput::ThreeFingerScroll) {
        // Shown only where the slide reaches the view (mitcad#3398).
        action->setToolTip(tr("What three fingers slid on the trackpad do in the view"));
      } else if (binding.input == NavigationInput::LeftRightButtons) {
        // Both buttons held together (mitcad#3864): a left drag alone keeps
        // selecting.
        action->setToolTip(tr("Hold both buttons and drag; a left drag alone still selects"));
      }
      m_table->setCellWidget(row, 1, action);
      m_table->setRowHidden(row, binding.input == NavigationInput::ThreeFingerScroll &&
                                     threeFingers == ThreeFingerOffer::Hidden);
      connect(action, &QComboBox::currentIndexChanged, this, [this, row, action] {
        if (m_settings.scheme != NavigationScheme::Custom) m_settings.customBindings = m_bindings;
        chooseCustom();
        m_settings.customBindings[row].action = static_cast<NavigationAction>(action->currentData().toInt());
        m_bindings = m_settings.customBindings;
        notify();
      });
    }
    m_table->resizeRowsToContents();
    m_guide->setNavigation(m_settings);
    QTimer::singleShot(0, m_table, [this] { revealFirstBinding(); });
  }
  void addSpeed(QFormLayout* form, const QString& title, const char* name, double NavigationSettings::*field) {
    auto* row = new QHBoxLayout;
    auto* slider = new QSlider(Qt::Horizontal);
    slider->setObjectName(QString::fromLatin1(name));
    slider->setMinimumWidth(70);
    slider->setRange(10, 400);
    slider->setSingleStep(10);
    slider->setPageStep(25);
    slider->setValue(int(std::lround(sanitizeNavigationSpeed(m_settings.*field) * 100)));
    auto* value = new QLabel(QStringLiteral("%1×").arg(slider->value() / 100.0, 0, 'f', 2));
    value->setMinimumWidth(48);
    auto* reset = new QPushButton(tr("Reset"));
    reset->setObjectName(QString::fromLatin1(name) + QStringLiteral("Reset"));
    reset->setToolTip(tr("Restores the default navigation speed"));
    row->addWidget(slider, 1);
    row->addWidget(value);
    row->addWidget(reset);
    form->addRow(title, row);
    connect(slider, &QSlider::valueChanged, this, [this, value, field](int position) {
      m_settings.*field = position / 100.0;
      value->setText(QStringLiteral("%1×").arg(m_settings.*field, 0, 'f', 2));
      notify();
    });
    connect(reset, &QPushButton::clicked, slider, [slider] { slider->setValue(100); });
  }
  void addFlag(QGridLayout* grid, int row, int column, const QString& title, const char* name, bool NavigationSettings::*field,
               const QString& tip = QString()) {
    auto* box = new QCheckBox(title);
    box->setObjectName(QString::fromLatin1(name));
    if (!tip.isEmpty()) box->setToolTip(tip);
    box->setChecked(m_settings.*field);
    grid->addWidget(box, row, column);
    connect(box, &QCheckBox::toggled, this, [this, field](bool value) { m_settings.*field = value; notify(); });
  }
  // The 3D mouse's tab (mitcad#951): what is connected, a hint while the
  // vendor's driver runs (mitcad#1981) and one while its own Dominant could
  // not be turned off (mitcad#5095), on or off, its speed, its Navigation
  // mode, each axis's action (mitcad#6563), on and reversed, the locks, the
  // dominant axis, its Lock horizon (mitcad#978), the cross-talk filter
  // (mitcad#1720) and its buttons' commands.
  void addSpaceMouse(QVBoxLayout* layout) {
    auto* group = new QWidget;
    group->setObjectName(QStringLiteral("navigationSpaceMouse"));
    auto* box = new QVBoxLayout(group);
    box->setContentsMargins(0, 0, 0, 0);
    const QString status = spaceMouseStatus().text;
    auto* found = new QLabel(status.isEmpty() ? tr("No 3D mouse found") : status);
    found->setObjectName(QStringLiteral("navigationSpaceMouseStatus"));
    found->setWordWrap(true);
    box->addWidget(found);
    // The vendor's driver can send wheel steps for the cap's Tilt, which
    // zoom the view (mitcad#1981); the view ignores the wheel during a
    // motion, and the line says how to stop it at the source.
    if (spaceMouseStatus().vendorDriver) {
      auto* driver = new QLabel(tr("The 3D mouse driver is running: in its settings for MitCad, turn off Tilt or "
                                   "set it to send nothing, so it does not zoom the view."));
      driver->setObjectName(QStringLiteral("navigationSpaceMouseDriverHint"));
      driver->setWordWrap(true);
      box->addWidget(driver);
    }
    // The driver's own Dominant, which MitCad could not turn off, or which
    // the device's motions show still on (mitcad#5095): with it on the
    // driver sends only the axis moved most, whatever Dominant axis only
    // and Ignore weaker axes below say.
    if (spaceMouseStatus().driverDominant) {
      auto* dominantHint = new QLabel(tr("The 3D mouse driver may send only the axis moved most: in its settings "
                                         "for MitCad, turn off Dominant, so the view can move along several axes "
                                         "at once."));
      dominantHint->setObjectName(QStringLiteral("navigationSpaceMouseDriverDominantHint"));
      dominantHint->setWordWrap(true);
      box->addWidget(dominantHint);
    }
    auto* on = new QCheckBox(tr("Use a 3D mouse"));
    on->setObjectName(QStringLiteral("navigationSpaceMouseOn"));
    on->setChecked(m_settings.spaceMouse.enabled);
    box->addWidget(on);
    connect(on, &QCheckBox::toggled, this, [this](bool value) {
      m_settings.spaceMouse.enabled = value;
      notify();
    });
    auto* speedForm = new QFormLayout;
    auto* speedRow = new QHBoxLayout;
    auto* slider = new QSlider(Qt::Horizontal);
    slider->setObjectName(QStringLiteral("navigationSpaceMouseSpeed"));
    slider->setMinimumWidth(70);
    slider->setRange(10, 400);
    slider->setSingleStep(10);
    slider->setPageStep(25);
    slider->setValue(int(std::lround(sanitizeSpaceMouseSpeed(m_settings.spaceMouse.speed) * 100)));
    auto* speedValue = new QLabel(QStringLiteral("%1×").arg(slider->value() / 100.0, 0, 'f', 2));
    speedValue->setMinimumWidth(48);
    auto* speedReset = new QPushButton(tr("Reset"));
    speedReset->setObjectName(QStringLiteral("navigationSpaceMouseSpeedReset"));
    speedReset->setToolTip(tr("Restores the default 3D mouse speed"));
    speedRow->addWidget(slider, 1);
    speedRow->addWidget(speedValue);
    speedRow->addWidget(speedReset);
    speedForm->addRow(tr("3D mouse speed:"), speedRow);
    // What follows the cap (mitcad#978).
    auto* mode = new QComboBox;
    mode->setObjectName(QStringLiteral("navigationSpaceMouseMode"));
    mode->addItem(tr("Object"), int(SpaceMouseMode::Object));
    mode->addItem(tr("Camera"), int(SpaceMouseMode::Camera));
    mode->addItem(tr("Fly"), int(SpaceMouseMode::Fly));
    mode->setCurrentIndex(std::max(0, mode->findData(int(m_settings.spaceMouse.mode))));
    mode->setToolTip(tr("What follows the cap: the model for Object, the camera for Camera and Fly"));
    // What Object mode turns the model about (mitcad#4007): the middle of
    // what is shown, or the selection. In the Navigation mode's row, so
    // that the tab grows no taller (mitcad#1751's limit); Camera and Fly
    // keep their own center, so it waits while they are chosen.
    auto* orbitCenter = new QComboBox;
    orbitCenter->setObjectName(QStringLiteral("navigationSpaceMouseOrbitCenter"));
    orbitCenter->addItem(tr("Model"), int(SpaceMouseOrbitCenter::Model));
    orbitCenter->addItem(tr("Selection"), int(SpaceMouseOrbitCenter::Selection));
    orbitCenter->setCurrentIndex(std::max(0, orbitCenter->findData(int(m_settings.spaceMouse.orbitCenter))));
    orbitCenter->setToolTip(tr("What the model turns about in Object mode: its middle, or the selection"));
    orbitCenter->setEnabled(m_settings.spaceMouse.mode == SpaceMouseMode::Object);
    auto* modeRow = new QHBoxLayout;
    modeRow->addWidget(mode);
    modeRow->addSpacing(12);
    auto* orbitCenterLabel = new QLabel(tr("Orbit center:"));
    orbitCenterLabel->setBuddy(orbitCenter);
    modeRow->addWidget(orbitCenterLabel);
    modeRow->addWidget(orbitCenter);
    modeRow->addStretch(1);
    speedForm->addRow(tr("Navigation mode:"), modeRow);
    box->addLayout(speedForm);
    connect(mode, &QComboBox::currentIndexChanged, this, [this, mode, orbitCenter] {
      m_settings.spaceMouse.mode = static_cast<SpaceMouseMode>(mode->currentData().toInt());
      orbitCenter->setEnabled(m_settings.spaceMouse.mode == SpaceMouseMode::Object);
      notify();
    });
    connect(orbitCenter, &QComboBox::currentIndexChanged, this, [this, orbitCenter] {
      m_settings.spaceMouse.orbitCenter = static_cast<SpaceMouseOrbitCenter>(orbitCenter->currentData().toInt());
      notify();
    });
    connect(slider, &QSlider::valueChanged, this, [this, speedValue](int position) {
      m_settings.spaceMouse.speed = position / 100.0;
      speedValue->setText(QStringLiteral("%1×").arg(m_settings.spaceMouse.speed, 0, 'f', 2));
      notify();
    });
    connect(speedReset, &QPushButton::clicked, slider, [slider] { slider->setValue(100); });
    // One row per axis: the motion of the view it drives (mitcad#6563, its
    // own by default), whether it moves the view, and its direction. The
    // rows stand closer, since the lists are higher than the check boxes,
    // so that the tab still fits a low screen.
    auto* axes = new QGridLayout;
    axes->setVerticalSpacing(4);
    axes->addWidget(new QLabel(tr("Axis")), 0, 0);
    axes->addWidget(new QLabel(tr("Action")), 0, 1);
    axes->addWidget(new QLabel(tr("On")), 0, 2);
    axes->addWidget(new QLabel(tr("Reverse")), 0, 3);
    const QString axisNames[6] = {tr("Pan left and right"), tr("Pan up and down"), tr("Zoom (pull and push)"),
                                  tr("Tilt forward and back"), tr("Spin"), tr("Roll sideways")};
    for (int axis = 0; axis < 6; ++axis) {
      const auto index = static_cast<std::size_t>(axis);
      axes->addWidget(new QLabel(axisNames[axis]), axis + 1, 0);
      auto* action = new QComboBox;
      action->setObjectName(QStringLiteral("navigationSpaceMouseAction%1").arg(axis));
      action->setAccessibleName(tr("%1 action").arg(axisNames[axis]));
      action->setToolTip(tr("How the view moves when you move the cap along this axis"));
      for (int motion = 0; motion < 6; ++motion) {
        action->addItem(axisNames[motion], motion);
      }
      action->setCurrentIndex(std::max(0, action->findData(int(m_settings.spaceMouse.actions[index]))));
      axes->addWidget(action, axis + 1, 1);
      auto* axisOn = new QCheckBox;
      axisOn->setObjectName(QStringLiteral("navigationSpaceMouseAxis%1").arg(axis));
      axisOn->setAccessibleName(tr("%1 on").arg(axisNames[axis]));
      axisOn->setChecked(m_settings.spaceMouse.axisOn[index]);
      axes->addWidget(axisOn, axis + 1, 2);
      auto* reverse = new QCheckBox;
      reverse->setObjectName(QStringLiteral("navigationSpaceMouseReverse%1").arg(axis));
      reverse->setAccessibleName(tr("%1 reversed").arg(axisNames[axis]));
      reverse->setChecked(m_settings.spaceMouse.reversed[index]);
      axes->addWidget(reverse, axis + 1, 3);
      connect(action, &QComboBox::currentIndexChanged, this, [this, index, action] {
        m_settings.spaceMouse.actions[index] = static_cast<SpaceMouseMotion>(action->currentData().toInt());
        notify();
      });
      connect(axisOn, &QCheckBox::toggled, this, [this, index](bool value) {
        m_settings.spaceMouse.axisOn[index] = value;
        notify();
      });
      connect(reverse, &QCheckBox::toggled, this, [this, index](bool value) {
        m_settings.spaceMouse.reversed[index] = value;
        notify();
      });
    }
    axes->setColumnStretch(0, 1);
    box->addLayout(axes);
    auto* locks = new SettingGridLayout;
    const auto lock = [this, locks](int row, int column, const QString& title, const char* name,
                                    bool SpaceMouseSettings::*field) {
      auto* check = new QCheckBox(title);
      check->setObjectName(QString::fromLatin1(name));
      check->setChecked(m_settings.spaceMouse.*field);
      locks->addWidget(check, row, column);
      connect(check, &QCheckBox::toggled, this, [this, field](bool value) {
        m_settings.spaceMouse.*field = value;
        notify();
      });
      return check;
    };
    lock(0, 0, tr("Lock rotation"), "navigationSpaceMouseLockRotation", &SpaceMouseSettings::lockRotation);
    // Beside Lock rotation, its row taking a third column so that the tab
    // grows no taller (mitcad#1751's limit): whether a 2D sketch starts with
    // the rotation locked (mitcad#4963; on by default, mitcad#1910).
    lock(0, 1, tr("Lock rotation in sketches"), "navigationSpaceMouseLockRotationInSketch",
         &SpaceMouseSettings::lockRotationInSketch)
        ->setToolTip(tr("Each new sketch starts with the rotation locked; Lock Rotation frees it for that sketch"));
    lock(0, 2, tr("Lock translation"), "navigationSpaceMouseLockTranslation", &SpaceMouseSettings::lockTranslation);
    auto* dominant =
        lock(1, 0, tr("Dominant axis only"), "navigationSpaceMouseDominant", &SpaceMouseSettings::dominantAxis);
    // The axis is held until the cap is released (mitcad#1720).
    dominant->setToolTip(tr("Only the axis moved most moves the view, and it stays the same until the 3D mouse is "
                            "released"));
    lock(1, 1, tr("Lock horizon"), "navigationSpaceMouseLockHorizon", &SpaceMouseSettings::lockHorizon)
        ->setToolTip(tr("Keeps Z upright and the view level; the roll axis does nothing"));
    box->addLayout(locks);
    // The cross-talk filter (mitcad#1720): Off, or the share of the
    // strongest axis below which an axis does nothing. Dominant axis only
    // keeps one axis anyway, so the filter waits while it is on.
    auto* crossTalkForm = new QFormLayout;
    auto* crossTalk = new QSpinBox;
    crossTalk->setObjectName(QStringLiteral("navigationSpaceMouseCrossTalk"));
    crossTalk->setRange(0, kSpaceMouseCrossTalkMax);
    crossTalk->setSingleStep(5);
    crossTalk->setSuffix(QStringLiteral(" %"));
    crossTalk->setSpecialValueText(tr("Off"));
    crossTalk->setValue(sanitizeSpaceMouseCrossTalk(m_settings.spaceMouse.crossTalk));
    crossTalk->setToolTip(tr("An axis moved less than this share of the most moved axis does not move the view"));
    crossTalk->setEnabled(!m_settings.spaceMouse.dominantAxis);
    crossTalkForm->addRow(tr("Ignore weaker axes:"), crossTalk);
    connect(crossTalk, &QSpinBox::valueChanged, this, [this](int percent) {
      m_settings.spaceMouse.crossTalk = percent;
      notify();
    });
    connect(dominant, &QCheckBox::toggled, crossTalk, [crossTalk](bool only) { crossTalk->setEnabled(!only); });
    // A button's row added by choice (mitcad#2678), on the cross-talk
    // filter's line, so that the tab grows no taller (mitcad#1751's
    // limit); a press of the button while the tab is shown adds it too.
    m_addChoice = new QComboBox;
    m_addChoice->setObjectName(QStringLiteral("navigationSpaceMouseAddChoice"));
    m_addChoice->setAccessibleName(tr("3D mouse button to add"));
    m_addChoice->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    m_addChoice->setMinimumContentsLength(10);
    m_addButton = new QPushButton(tr("Add Button"));
    m_addButton->setObjectName(QStringLiteral("navigationSpaceMouseAdd"));
    auto* crossTalkRow = new QHBoxLayout;
    crossTalkRow->addLayout(crossTalkForm);
    crossTalkRow->addStretch(1);
    crossTalkRow->addWidget(m_addChoice);
    crossTalkRow->addWidget(m_addButton);
    box->addLayout(crossTalkRow);
    connect(m_addButton, &QPushButton::clicked, this, [this] {
      bool ok = false;
      const int button = m_addChoice->currentData().toInt(&ok);
      if (ok) {
        showSpaceMouseButton(button);
      }
    });
    // The buttons' rows (mitcad#2678): the first two, every button with
    // an entry of its own (a command, or None chosen) and every button the
    // device has pressed; padding has none.
    m_spaceButtons = new QTableWidget(0, 2);
    m_spaceButtons->setObjectName(QStringLiteral("navigationSpaceMouseButtons"));
    mac::styleListTable(m_spaceButtons);
    m_spaceButtons->setHorizontalHeaderLabels({tr("Button"), tr("Command")});
    m_spaceButtons->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    m_spaceButtons->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Stretch);
    m_spaceButtons->verticalHeader()->hide();
    m_spaceButtons->setSelectionMode(QAbstractItemView::NoSelection);
    m_spaceButtons->setAccessibleName(tr("3D mouse buttons"));
    m_spaceButtons->setAccessibleDescription(
        tr("Press a button on the 3D mouse while this tab is shown to show its row"));
    const std::uint32_t pressed = spaceMouseStatus().buttonsPressed;
    for (int button = 0; button < kSpaceMouseButtonCount; ++button) {
      if (button < 2 || spaceMouseButtonAssigned(m_settings.spaceMouse, button) ||
          (pressed & (std::uint32_t(1) << button)) != 0) {
        insertSpaceMouseRow(button);
      }
    }
    fitSpaceMouseRows();
    refreshSpaceMouseAddChoice();
    box->addWidget(m_spaceButtons);
    layout->addWidget(group);
  }
  // A button's name in the table and the add choice: its number, and the
  // connected device's key there when known (spaceMouseKeyName,
  // mitcad#2678).
  QString spaceMouseButtonText(int button) const {
    const QString key = spaceMouseKeyName(spaceMouseStatus().device, button);
    return key.isEmpty() ? tr("Button %1").arg(button + 1) : tr("Button %1 (%2)").arg(button + 1).arg(key);
  }
  int spaceMouseRow(int button) const {
    const auto at = std::lower_bound(m_buttonRows.begin(), m_buttonRows.end(), button);
    return at != m_buttonRows.end() && *at == button ? int(at - m_buttonRows.begin()) : -1;
  }
  bool hasSpaceMouseRow(int button) const { return spaceMouseRow(button) >= 0; }
  // A button's row in the order of the buttons, its command chosen from
  // the offered ones (and a bound command the list does not offer).
  void insertSpaceMouseRow(int button) {
    const auto at = std::lower_bound(m_buttonRows.begin(), m_buttonRows.end(), button);
    if (at != m_buttonRows.end() && *at == button) {
      return;
    }
    const int row = int(at - m_buttonRows.begin());
    m_buttonRows.insert(at, button);
    m_spaceButtons->insertRow(row);
    auto* label = new QTableWidgetItem(spaceMouseButtonText(button));
    label->setFlags(Qt::ItemIsEnabled);
    m_spaceButtons->setItem(row, 0, label);
    auto* command = new QComboBox;
    command->setObjectName(QStringLiteral("navigationSpaceMouseButton%1").arg(button));
    command->setAccessibleName(tr("Command of button %1").arg(button + 1));
    command->addItem(tr("None"), QString());
    for (const auto& entry : m_buttonCommands) {
      command->addItem(entry.second, entry.first);
    }
    const QString bound = m_settings.spaceMouse.buttons.value(button);
    if (!bound.isEmpty() && command->findData(bound) < 0) {
      command->addItem(bound, bound); // a command this list does not offer keeps its binding
    }
    command->setCurrentIndex(std::max(0, command->findData(bound)));
    m_spaceButtons->setCellWidget(row, 1, command);
    connect(command, &QComboBox::currentIndexChanged, this,
            [this, button, command] { chooseSpaceMouseButton(button, command->currentData().toString()); });
    // None chosen on a row that shows None for padding is the user's None
    // from then on, which a device's default does not fill.
    connect(command, &QComboBox::activated, this,
            [this, button, command] { chooseSpaceMouseButton(button, command->currentData().toString()); });
  }
  void chooseSpaceMouseButton(int button, const QString& id) {
    const SpaceMouseSettings& now = m_settings.spaceMouse;
    if (now.buttons.value(button) == id && (!id.isEmpty() || spaceMouseButtonSetToNone(now, button))) {
      return;
    }
    setSpaceMouseButton(m_settings.spaceMouse, button, id);
    notify();
  }
  // The table as high as four rows (all of them when fewer), as before.
  void fitSpaceMouseRows() {
    m_spaceButtons->resizeRowsToContents();
    const int rows = std::max(1, std::min(m_spaceButtons->rowCount(), 4));
    m_spaceButtons->setFixedHeight(rows * m_spaceButtons->rowHeight(0) +
                                   m_spaceButtons->horizontalHeader()->sizeHint().height() +
                                   2 * m_spaceButtons->frameWidth());
  }
  // The add choice offers the buttons without a row; with none left it
  // and Add Button are disabled and say why.
  void refreshSpaceMouseAddChoice() {
    const QSignalBlocker blocker(m_addChoice);
    m_addChoice->clear();
    for (int button = 0; button < kSpaceMouseButtonCount; ++button) {
      if (!hasSpaceMouseRow(button)) {
        m_addChoice->addItem(spaceMouseButtonText(button), button);
      }
    }
    const bool any = m_addChoice->count() > 0;
    m_addChoice->setEnabled(any);
    m_addButton->setEnabled(any);
    m_addChoice->setToolTip(any ? tr("A 3D mouse button without a row") : tr("Every 3D mouse button has a row"));
    m_addButton->setToolTip(any ? tr("Adds a row for the chosen 3D mouse button")
                                : tr("Every 3D mouse button has a row"));
  }

  NavigationSettings m_settings;
  QVector<QPair<QString, QString>> m_buttonCommands;
  QVector<NavigationBinding> m_bindings;
  QComboBox* m_scheme = nullptr;
  QComboBox* m_seed = nullptr;
  QTableWidget* m_table = nullptr;
  NavigationGuide* m_guide = nullptr;
  QLabel* m_hint = nullptr;
  bool m_geometryLogPending = false;
  // The 3D Mouse tab, its buttons' table, the buttons its rows show in
  // their order, and the add choice (mitcad#2678).
  QWidget* m_spacePage = nullptr;
  QTableWidget* m_spaceButtons = nullptr;
  std::vector<int> m_buttonRows;
  QComboBox* m_addChoice = nullptr;
  QPushButton* m_addButton = nullptr;
  // The Mouse Gestures tab (mitcad#3225): the commands offered, which drag
  // is the gesture, and the directions' choices in their order.
  QVector<QPair<QString, QString>> m_gestureCommands;
  QLabel* m_gestureKeys = nullptr;
  std::vector<QComboBox*> m_gestureCommandBoxes;
};

} // namespace mitcad
