// SPDX-License-Identifier: MIT
// The Sketch Palette's symbol filter (mitcad#3239, GitHub
// mitcad/Mitcad#1104): Filter on Show constraints' row opens a list of the
// constraint symbol types the edited sketch has, A to Z by their names
// (Fix among them when a fixed point or curve shows its symbol), with
// Select All and Deselect All, and Projected geometry apart from them. OK
// applies the choices (SketchController::applySymbolFilter); Cancel, Esc
// or a click elsewhere leaves the filter as it was. While a filter is on,
// the button reads Filtered and shows checked (the accent's outline in
// both layouts), and Remove Filter (×) beside it turns it off; Filter
// then offers the last applied choices again, until the sketch edit ends.
#include "SketchPalette.hpp"

#include <QCheckBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QFrame>
#include <QHBoxLayout>
#include <QHash>
#include <QLabel>
#include <QPushButton>
#include <QScreen>
#include <QSignalBlocker>
#include <QToolButton>
#include <QVBoxLayout>

#include <algorithm>
#include <memory>
#include <utility>
#include <vector>

#include "../framework/ChromeStyle.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "SketchController.hpp"
#include "SketchTool.hpp"
#include "SymbolFilter.hpp"

namespace mitcad::sketch {
namespace {

// A symbol type's name in the list: the constraint's, and Fix for a fixed
// point's or curve's symbol (not the command's Fix/Unfix).
QString symbolTypeName(const QString& type) {
  if (type == QStringLiteral("fix")) {
    return SketchPalette::tr("Fix");
  }
  return constraintName(type);
}

// "Coincident (x), Equal ( ), ...; Projected geometry (x)", for UI tests.
QString choicesLine(const std::vector<std::pair<QString, QCheckBox*>>& boxes, const QCheckBox* projected) {
  QStringList parts;
  for (const auto& [type, box] : boxes) {
    parts << QStringLiteral("%1 (%2)").arg(box->text(), box->isChecked() ? QStringLiteral("x") : QStringLiteral(" "));
  }
  return QStringLiteral("%1; %2 (%3)")
      .arg(parts.isEmpty() ? QStringLiteral("no symbol types") : parts.join(QStringLiteral(", ")), projected->text(),
           projected->isChecked() ? QStringLiteral("x") : QStringLiteral(" "));
}

} // namespace

void SketchPalette::addSymbolFilter(QHBoxLayout* row) {
  m_symbolFilter = new QToolButton;
  m_symbolFilter->setObjectName(QStringLiteral("paletteSymbolFilter"));
  m_symbolFilter->setIcon(themeIcon(QStringLiteral("filter")));
  m_symbolFilter->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  m_symbolFilter->setCheckable(true);
  m_symbolFilter->setAutoRaise(true);
  m_symbolFilter->setFocusPolicy(Qt::NoFocus);
  m_symbolFilterClear = new QToolButton;
  m_symbolFilterClear->setObjectName(QStringLiteral("paletteSymbolFilterClear"));
  m_symbolFilterClear->setIcon(themeIcon(QStringLiteral("close")));
  m_symbolFilterClear->setAccessibleName(tr("Remove Filter"));
  m_symbolFilterClear->setToolTip(tr("Remove Filter: show every constraint symbol and the projected geometry again"));
  m_symbolFilterClear->setAutoRaise(true);
  m_symbolFilterClear->setFocusPolicy(Qt::NoFocus);
  m_symbolFilterClear->hide();
  if (chromeStyle() == ChromeStyle::Floating) {
    setFlatCardButton(m_symbolFilter);
    setFlatCardButton(m_symbolFilterClear);
  }
  // In the Docked layout too (mitcad#3709): checked, the accent's outline,
  // not the platform style's fill.
  styleButton(m_symbolFilter);
  styleButton(m_symbolFilterClear);
  row->addWidget(m_symbolFilter);
  row->addWidget(m_symbolFilterClear);
  connect(m_symbolFilter, &QToolButton::clicked, this, [this] {
    // A click shows the list; the checked state stays the filter's.
    refreshSymbolFilter();
    openSymbolFilter();
  });
  connect(m_symbolFilterClear, &QToolButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Palette: Remove Filter");
    m_c.clearSymbolFilter();
  });
  refreshSymbolFilter();
}

void SketchPalette::refreshSymbolFilter() {
  if (m_symbolFilter == nullptr) {
    return;
  }
  const SymbolFilter& filter = m_c.symbolFilter();
  const bool on = filter.active();
  {
    const QSignalBlocker block(m_symbolFilter);
    m_symbolFilter->setChecked(on);
  }
  // The word tells it as well as the outline, without colour.
  m_symbolFilter->setText(on ? tr("Filtered") : tr("Filter"));
  m_symbolFilter->setToolTip(on ? tr("Some constraint symbols or the projected geometry are hidden: click to "
                                     "change what is shown")
                                : tr("Choose the constraint symbols and whether the projected geometry is shown"));
  m_symbolFilterClear->setVisible(on);
  const QString line = on ? QStringLiteral("on") : QStringLiteral("off");
  if (line != m_loggedSymbolFilter) {
    m_loggedSymbolFilter = line;
    // "Palette symbol filter button: on", for UI tests.
    qDebug().noquote() << QStringLiteral("Palette symbol filter button: %1").arg(line);
  }
}

void SketchPalette::openSymbolFilter() {
  if (!m_c.isActive()) {
    return;
  }
  if (m_symbolFilterPopup != nullptr) {
    m_symbolFilterPopup->close();
  }
  const SymbolFilter& filter = m_c.symbolFilter();
  QHash<QString, QString> names;
  const QStringList present = m_c.symbolTypes();
  for (const QString& type : present) {
    names.insert(type, symbolTypeName(type));
  }
  const QStringList types = sortedSymbolTypes(present, names);

  auto* popup = new QFrame(this, Qt::Popup);
  popup->setAttribute(Qt::WA_DeleteOnClose);
  popup->setObjectName(QStringLiteral("paletteSymbolFilterPopup"));
  popup->setAccessibleName(tr("Constraint symbol filter"));
  popup->setFrameShape(QFrame::StyledPanel);
  m_symbolFilterPopup = popup;
  auto* column = new QVBoxLayout(popup);
  column->setContentsMargins(8, 8, 8, 8);
  column->setSpacing(4);

  auto boxes = std::make_shared<std::vector<std::pair<QString, QCheckBox*>>>();
  if (types.isEmpty()) {
    auto* none = new QLabel(tr("This sketch has no constraint symbols."));
    none->setObjectName(QStringLiteral("paletteSymbolFilterNone"));
    column->addWidget(none);
  }
  for (const QString& type : types) {
    auto* box = new QCheckBox(names.value(type));
    box->setObjectName(QStringLiteral("paletteSymbolFilter_") + type);
    box->setChecked(filter.chosen(type));
    column->addWidget(box);
    boxes->emplace_back(type, box);
  }
  // Select All and Deselect All for the constraint types in one action.
  auto* all = new QPushButton(tr("Select All"));
  all->setObjectName(QStringLiteral("paletteSymbolFilterSelectAll"));
  auto* clear = new QPushButton(tr("Deselect All"));
  clear->setObjectName(QStringLiteral("paletteSymbolFilterDeselectAll"));
  all->setEnabled(!types.isEmpty());
  clear->setEnabled(!types.isEmpty());
  for (QPushButton* button : {all, clear}) {
    button->setAutoDefault(false);
  }
  {
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 4, 0, 0);
    row->addWidget(all);
    row->addWidget(clear);
    row->addStretch(1);
    column->addLayout(row);
  }
  // The projected points and curves, apart from the symbol types.
  auto* projected = new QCheckBox(tr("Projected geometry"));
  projected->setObjectName(QStringLiteral("paletteSymbolFilterProjected"));
  projected->setToolTip(tr("Draw the projected points and curves of this sketch"));
  projected->setChecked(filter.projectedChosen());
  column->addSpacing(6);
  column->addWidget(projected);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->setObjectName(QStringLiteral("paletteSymbolFilterButtons"));
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("paletteSymbolFilterOk"));
  ok->setDefault(true);
  buttons->button(QDialogButtonBox::Cancel)->setObjectName(QStringLiteral("paletteSymbolFilterCancel"));
  column->addSpacing(4);
  column->addWidget(buttons);

  const auto logChoices = [boxes, projected](const char* what) {
    // "Palette symbol filter choices: Coincident (x), Fix ( ); Projected
    // geometry (x)", for UI tests.
    qDebug().noquote() << QStringLiteral("Palette symbol filter %1: %2")
                              .arg(QLatin1String(what), choicesLine(*boxes, projected));
  };
  const auto setAll = [boxes, logChoices](bool on) {
    for (const auto& entry : *boxes) {
      const QSignalBlocker block(entry.second);
      entry.second->setChecked(on);
    }
    logChoices("choices");
  };
  connect(all, &QPushButton::clicked, popup, [setAll] { setAll(true); });
  connect(clear, &QPushButton::clicked, popup, [setAll] { setAll(false); });
  for (const auto& entry : *boxes) {
    connect(entry.second, &QCheckBox::toggled, popup, [logChoices] { logChoices("choices"); });
  }
  connect(projected, &QCheckBox::toggled, popup, [logChoices] { logChoices("choices"); });
  connect(buttons, &QDialogButtonBox::accepted, this, [this, popup, boxes, types, projected] {
    QStringList shown;
    for (const auto& [type, box] : *boxes) {
      if (box->isChecked()) {
        shown << type;
      }
    }
    const bool projectedOn = projected->isChecked();
    qDebug().noquote() << QStringLiteral("Palette symbol filter applied: %1")
                              .arg(choicesLine(*boxes, projected));
    popup->close();
    m_c.applySymbolFilter(types, shown, projectedOn);
  });
  connect(buttons, &QDialogButtonBox::rejected, popup, [popup] {
    qDebug().noquote() << QStringLiteral("Palette symbol filter cancelled");
    popup->close();
  });
  logChoices("opened");

  // Under the button, kept on its screen.
  popup->adjustSize();
  QPoint at = m_symbolFilter->mapToGlobal(QPoint(0, m_symbolFilter->height()));
  if (const QScreen* screen = m_symbolFilter->screen()) {
    const QRect room = screen->availableGeometry();
    at.setX(std::clamp(at.x(), room.left(), std::max(room.left(), room.right() - popup->width())));
    if (at.y() + popup->height() > room.bottom()) {
      at.setY(std::max(room.top(), m_symbolFilter->mapToGlobal(QPoint(0, 0)).y() - popup->height()));
    }
  }
  popup->move(at);
  popup->show();
}

} // namespace mitcad::sketch
