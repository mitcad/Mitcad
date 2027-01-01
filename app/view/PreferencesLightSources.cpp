// SPDX-License-Identifier: MIT
// Preferences › Display › Light sources (mitcad#4698, GitHub
// mitcad/Mitcad#1630; view/ViewLighting.hpp, app/COMMANDS.md "Light sources
// of the modeling view"): the section's controls, its Preview, and how a
// change reaches the view and the settings.

#include "ViewController.hpp"

#include <array>
#include <memory>

#include <QCheckBox>
#include <QDebug>
#include <QDialog>
#include <QGridLayout>
#include <QGroupBox>
#include <QLabel>
#include <QPushButton>
#include <QSpinBox>
#include <QVBoxLayout>

#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Theme.hpp"
#include "LightingPreview.hpp"
#include "ShadedBrightnessPreference.hpp"
#include "ViewLighting.hpp"

namespace mitcad {

QWidget* ViewController::lightSourcesSection(QWidget* host, QDialog* dialog, const std::function<void()>& saved,
                                             std::function<void(int)>& darkBrightnessShown) {
  // A group of its own with its title: the section's heading in the dialog's
  // Display group and in the Settings window's pane alike, which the search
  // finds (PreferencesSearch indexes group titles, check boxes and labels
  // with a buddy). No mnemonics: no letter of these labels is free on this
  // page; Tab reaches every control in the order shown.
  auto* box = new QGroupBox(tr("Light sources"));
  box->setObjectName(QStringLiteral("preferencesLightSources"));
  auto* column = new QVBoxLayout(box);
  auto* grid = new QGridLayout;
  grid->setHorizontalSpacing(8);
  grid->setVerticalSpacing(4);
  column->addLayout(grid);

  // What the section shows, the view lit with it as it changes.
  const auto shown = std::make_shared<ViewLighting>(savedViewLighting());
  auto* preview = new LightingPreview;
  preview->setAccessibleName(tr("Preview of the light sources"));
  preview->setToolTip(tr("A sphere and a box lit as the 3D view lights shaded bodies"));
  preview->setBodyColor(viewColor(ColorRole::Body, false));
  // Brightness in Dark as the page shows it, and the preview over the view's
  // background: both follow a theme or a background that changes while
  // Preferences is open (Apply, mitcad#7750; at once in the Settings window).
  const auto darkBrightness = std::make_shared<int>(savedDarkShadedBrightness());
  const auto surround = [this, preview, darkBrightness] {
    QColor top;
    QColor bottom;
    m_viewer.backgroundColors(top, bottom);
    preview->setBackground(top, bottom);
    preview->setBrightness(shadedBrightnessFor(isDarkTheme(), *darkBrightness) / 100.0);
  };
  surround();
  // After ViewController's own answer to the theme, connected first.
  connect(&m_viewer, &OcctViewer::themeChanged, preview, surround);
  preview->setLighting(*shown);
  darkBrightnessShown = [preview, darkBrightness](int percent) {
    *darkBrightness = percent;
    preview->setBrightness(shadedBrightnessFor(isDarkTheme(), percent) / 100.0);
  };

  // A change: the Preview and the view at once; saved at once in the
  // Settings window, by OK and Apply in the dialog.
  const bool live = dialog == nullptr;
  const auto save = [shown] {
    if (saveViewLighting(*shown)) {
      qDebug().noquote() << QStringLiteral("Preferences: light sources %1").arg(shown->describe());
    }
  };
  const auto changed = [this, shown, preview, save, saved, live] {
    preview->setLighting(*shown);
    applyLighting(*shown);
    if (live) {
      save();
      if (saved) {
        saved();
      }
    }
  };
  if (!live) {
    connect(dialog, &QDialog::accepted, box, save);
    // Queued: once the whole save has run, a chosen background with it.
    connect(dialog, &QDialog::accepted, preview, surround, Qt::QueuedConnection);
  }

  // The column headers.
  const auto header = [grid](const QString& text, int columnIndex) {
    auto* label = new QLabel(text);
    grid->addWidget(label, 0, columnIndex, Qt::AlignLeft | Qt::AlignBottom);
  };
  header(tr("Horizontal Angle"), 1);
  header(tr("Vertical Angle"), 2);
  header(tr("Color"), 3);
  header(tr("Intensity"), 4);

  const auto intensitySpin = [](const QString& objectName, int value) {
    auto* spin = new QSpinBox;
    spin->setObjectName(objectName);
    spin->setRange(kMinLightIntensity, kMaxLightIntensity);
    spin->setSingleStep(5);
    spin->setSuffix(tr(" %"));
    spin->setValue(value);
    spin->setKeyboardTracking(false); // a typed value is taken when complete
    return spin;
  };
  // A color button as Body edge color has: a swatch and the color's name.
  const auto colorButton = [](const QString& objectName, const QColor& color) {
    auto* button = new QPushButton;
    button->setObjectName(objectName);
    button->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
    button->setIcon(swatchIcon(color));
    button->setText(color.name());
    return button;
  };
  const auto pickColor = [host](QPushButton* button, QColor& color, const QString& title) {
    const QColor picked = dialogColor(color, host, title);
    if (!picked.isValid()) {
      return false;
    }
    color = QColor(picked.rgb()); // opaque
    button->setIcon(swatchIcon(color));
    button->setText(color.name());
    return true;
  };

  struct Row {
    ViewLightRole role;
    QString name;
    QString colorTitle;
    QString tip;
  };
  const std::array<Row, kViewLightCount> rows = {{
      {ViewLightRole::Main, tr("Main light"), tr("Main Light Color"), tr("The strongest light, which shapes the faces")},
      {ViewLightRole::Back, tr("Backlight"), tr("Backlight Color"),
       tr("A light from behind the model that brings out its outline and faces turned away")},
      {ViewLightRole::Fill, tr("Fill light"), tr("Fill Light Color"),
       tr("A weaker light from the other side that lifts the shadows of the main light")},
  }};
  int gridRow = 1;
  for (const Row& row : rows) {
    const QString id = viewLightId(row.role);
    const int index = static_cast<int>(row.role);
    const DirectionalViewLight& light = shown->lights[static_cast<std::size_t>(index)];
    auto* on = new QCheckBox(row.name);
    on->setObjectName(QStringLiteral("light_%1_on").arg(id));
    on->setChecked(light.on);
    on->setToolTip(row.tip);
    auto* horizontal = new QSpinBox;
    horizontal->setObjectName(QStringLiteral("light_%1_horizontal").arg(id));
    horizontal->setRange(kMinLightHorizontal, kMaxLightHorizontal);
    horizontal->setWrapping(true); // all the way round
    horizontal->setSingleStep(5);
    horizontal->setSuffix(QStringLiteral("°"));
    horizontal->setValue(light.horizontal);
    horizontal->setKeyboardTracking(false);
    horizontal->setAccessibleName(tr("%1, horizontal angle").arg(row.name));
    horizontal->setToolTip(tr("Where the light comes from around the view: 0° from the viewer, positive from the right"));
    auto* vertical = new QSpinBox;
    vertical->setObjectName(QStringLiteral("light_%1_vertical").arg(id));
    vertical->setRange(kMinLightVertical, kMaxLightVertical);
    vertical->setSingleStep(5);
    vertical->setSuffix(QStringLiteral("°"));
    vertical->setValue(light.vertical);
    vertical->setKeyboardTracking(false);
    vertical->setAccessibleName(tr("%1, vertical angle").arg(row.name));
    vertical->setToolTip(tr("How high the light comes from: 0° level with the view, positive from above"));
    auto* color = colorButton(QStringLiteral("light_%1_color").arg(id), light.color);
    color->setAccessibleName(tr("%1, color").arg(row.name));
    color->setToolTip(tr("The color of the light"));
    auto* intensity = intensitySpin(QStringLiteral("light_%1_intensity").arg(id), light.intensity);
    intensity->setAccessibleName(tr("%1, intensity").arg(row.name));
    intensity->setToolTip(tr("How strong the light is; the lights together set how bright the faces are"));
    grid->addWidget(on, gridRow, 0);
    grid->addWidget(horizontal, gridRow, 1);
    grid->addWidget(vertical, gridRow, 2);
    grid->addWidget(color, gridRow, 3);
    grid->addWidget(intensity, gridRow, 4);
    ++gridRow;
    // A light turned off keeps its settings, shown but not to be changed.
    const auto enable = [horizontal, vertical, color, intensity](bool enabled) {
      for (QWidget* control : std::initializer_list<QWidget*>{horizontal, vertical, color, intensity}) {
        control->setEnabled(enabled);
      }
    };
    enable(light.on);
    const auto lightAt = [shown, index]() -> DirectionalViewLight& {
      return shown->lights[static_cast<std::size_t>(index)];
    };
    connect(on, &QCheckBox::toggled, box, [lightAt, enable, changed](bool checked) {
      lightAt().on = checked;
      enable(checked);
      changed();
    });
    connect(horizontal, &QSpinBox::valueChanged, box, [lightAt, changed](int degrees) {
      lightAt().horizontal = degrees;
      changed();
    });
    connect(vertical, &QSpinBox::valueChanged, box, [lightAt, changed](int degrees) {
      lightAt().vertical = degrees;
      changed();
    });
    connect(intensity, &QSpinBox::valueChanged, box, [lightAt, changed](int percent) {
      lightAt().intensity = percent;
      changed();
    });
    const QString colorTitle = row.colorTitle;
    connect(color, &QPushButton::clicked, box, [color, lightAt, pickColor, changed, colorTitle] {
      if (pickColor(color, lightAt().color, colorTitle)) {
        changed();
      }
    });
  }
  // The Ambient light: a color and an intensity, from everywhere at once.
  auto* ambientColor = colorButton(QStringLiteral("light_ambient_color"), shown->ambientColor);
  ambientColor->setToolTip(tr("The color of the light that reaches every face alike"));
  auto* ambientLabel = new QLabel(tr("Ambient light"));
  ambientLabel->setBuddy(ambientColor);
  ambientLabel->setToolTip(tr("Light that reaches every face alike, so that no face is black"));
  ambientColor->setAccessibleName(tr("Ambient light, color"));
  auto* ambientIntensity = intensitySpin(QStringLiteral("light_ambient_intensity"), shown->ambientIntensity);
  ambientIntensity->setAccessibleName(tr("Ambient light, intensity"));
  ambientIntensity->setToolTip(tr("How strong the light that reaches every face is"));
  grid->addWidget(ambientLabel, gridRow, 0);
  grid->addWidget(ambientColor, gridRow, 3);
  grid->addWidget(ambientIntensity, gridRow, 4);
  grid->setColumnStretch(5, 1);
  connect(ambientIntensity, &QSpinBox::valueChanged, box, [shown, changed](int percent) {
    shown->ambientIntensity = percent;
    changed();
  });
  const QString ambientTitle = tr("Ambient Light Color");
  connect(ambientColor, &QPushButton::clicked, box, [ambientColor, shown, pickColor, changed, ambientTitle] {
    if (pickColor(ambientColor, shown->ambientColor, ambientTitle)) {
      changed();
    }
  });

  // What the shaded view adds to the lights (mitcad#8209,
  // view/ShadingEffects.hpp), in the view at once as a light's change.
  const auto effect = [box, column, shown, changed](const QString& objectName, const QString& text, const QString& tip,
                                                    bool ViewLighting::*on) {
    auto* check = new QCheckBox(text);
    check->setObjectName(objectName);
    check->setToolTip(tip);
    check->setChecked((*shown).*on);
    column->addWidget(check);
    connect(check, &QCheckBox::toggled, box, [shown, changed, on](bool checked) {
      (*shown).*on = checked;
      changed();
    });
  };
  column->addSpacing(8);
  effect(QStringLiteral("light_ground_shadows"), tr("Ground shadows"),
         tr("A soft shadow under the lowest body shown, in the shaded styles; not seen from below"),
         &ViewLighting::groundShadows);
  effect(QStringLiteral("light_ambient_occlusion"), tr("Ambient occlusion"),
         tr("Darkens recesses and places where faces lie close together, in the shaded styles"),
         &ViewLighting::ambientOcclusion);

  // The Preview under the lights.
  auto* previewLabel = new QLabel(tr("Preview"));
  column->addSpacing(8);
  column->addWidget(previewLabel);
  column->addWidget(preview);
  qDebug().noquote() << QStringLiteral("Preferences light sources shown: %1").arg(shown->describe());
  return box;
}

} // namespace mitcad
