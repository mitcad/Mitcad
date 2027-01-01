// SPDX-License-Identifier: MIT
#include "SketchPalette.hpp"

#include <QAction>
#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QHBoxLayout>
#include <QEvent>
#include <QGridLayout>
#include <QGroupBox>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QJsonObject>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QList>
#include <QLocale>
#include <QMenu>
#include <QPainter>
#include <QPixmap>
#include <QPoint>
#include <QRect>
#include <QAbstractButton>
#include <QPalette>
#include <QPushButton>
#include <QRadioButton>
#include <QResizeEvent>
#include <QSignalBlocker>
#include <QStyle>
#include <QStyleOptionButton>
#include <QStringList>
#include <QTextDocumentFragment>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>
#include <QtMath>

#include <algorithm>
#include <cstdlib>
#include <functional>
#include <initializer_list>
#include <utility>

#include "../framework/Application.hpp"
#include "../framework/CommandLayout.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Command.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Language.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PreferenceLinks.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/ToolVariants.hpp"
#include "../framework/Ribbon.hpp"
#include "../mcp/LogNames.hpp"
#include "AutoConstraint.hpp"
#include "PaletteCreateTools.hpp"
#include "PaletteFamilyButton.hpp"
#include "PaletteSections.hpp"
#include "PaletteTexts.hpp"
#include "PaletteWarnings.hpp"
#include "SketchController.hpp"
#include "SketchPreferences.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/WrappedCheckText.hpp" // Project Body References as Construction (mitcad#5897)

namespace mitcad::sketch {
namespace {

// What the sketch lies on, beside the title (mitcad#4296): one line cut
// with "…" to the room the title row leaves, the whole line in its
// tooltip. It asks for no width and no row of its own, so a long line
// makes the palette neither wider nor taller (the Create buttons stay
// where the UI tests and the eye find them).
class PlaneLine : public QLabel {
public:
  PlaneLine() {
    setTextFormat(Qt::PlainText);
    setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
  }
  void setFullText(const QString& text) {
    m_full = text;
    setToolTip(text);
    showElided();
  }
  QSize sizeHint() const override { return {0, QLabel::sizeHint().height()}; }
  QSize minimumSizeHint() const override { return {0, QLabel::minimumSizeHint().height()}; }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QLabel::resizeEvent(event);
    showElided();
  }

private:
  void showElided() { setText(fontMetrics().elidedText(m_full, Qt::ElideRight, std::max(0, width()))); }

  QString m_full;
};

// A wrapped check text that asks for the height it takes at the width it
// has. The palette lays its rows out at their size hints, and a wrapping
// label's hint is that of a narrow, squarish text: Project Body References
// as Construction, whole on one line, held a second, empty one, and in a
// 1024 x 768 window the Show section under it was out of the card's sight.
// Before its first layout it asks for one line. `heightChanged` is called
// when it asks for another height than before.
class FittedCheckText : public WrappedCheckText {
public:
  using WrappedCheckText::WrappedCheckText;
  std::function<void()> heightChanged;

  QSize sizeHint() const override {
    QSize hint = WrappedCheckText::sizeHint();
    hint.setHeight(m_width > 0 ? heightForWidth(m_width) : minimumSizeHint().height());
    return hint;
  }

protected:
  void resizeEvent(QResizeEvent* event) override {
    WrappedCheckText::resizeEvent(event);
    if (event->size().width() == m_width) {
      return;
    }
    const int before = sizeHint().height();
    m_width = event->size().width();
    if (sizeHint().height() != before) {
      updateGeometry();
      if (heightChanged) {
        heightChanged();
      }
    }
  }

private:
  int m_width = 0; // as laid out last
};

// The 3D Sketch box's row (mitcad#6971): the box at the left, Flip Sketch
// and Look At at the right. Where the three do not fit side by side (a
// longer translation, larger text in a narrow palette) Flip Sketch has a
// line of its own under Look At, so that no text is cut. The row asks for
// the width of the box and Look At alone: Flip Sketch never makes the
// palette wider. `lineChanged` is called when it changes its line.
class FlipRow : public QWidget {
public:
  FlipRow(QWidget* box, QWidget* flip, QWidget* lookAt, int spacing)
      : m_box(box), m_flip(flip), m_lookAt(lookAt), m_spacing(spacing < 0 ? 6 : spacing) {
    auto* lines = new QVBoxLayout(this);
    lines->setContentsMargins(0, 0, 0, 0);
    lines->setSpacing(m_spacing);
    m_first = new QHBoxLayout;
    m_first->setSpacing(m_spacing);
    m_first->addWidget(box);
    m_first->addStretch(1);
    m_first->addWidget(flip, 0, Qt::AlignVCenter);
    m_first->addWidget(lookAt, 0, Qt::AlignVCenter);
    lines->addLayout(m_first);
    m_second = new QHBoxLayout;
    m_second->setSpacing(m_spacing);
    lines->addLayout(m_second);
  }
  std::function<void()> lineChanged;

  QSize sizeHint() const override { return {leastWidth(), QWidget::sizeHint().height()}; }
  QSize minimumSizeHint() const override { return {leastWidth(), QWidget::minimumSizeHint().height()}; }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    fit();
  }
  bool event(QEvent* event) override {
    const bool handled = QWidget::event(event);
    // Another text size or language: other widths.
    if (event->type() == QEvent::LayoutRequest) {
      fit();
    }
    return handled;
  }

private:
  int leastWidth() const {
    return std::max(m_box->sizeHint().width() + m_spacing + m_lookAt->sizeHint().width(), m_flip->sizeHint().width());
  }
  void fit() {
    const int joined = m_box->sizeHint().width() + m_flip->sizeHint().width() + m_lookAt->sizeHint().width() +
                       2 * m_spacing;
    const bool fits = width() >= joined;
    if (fits == m_joined) {
      return;
    }
    m_joined = fits;
    if (fits) {
      m_second->removeWidget(m_flip);
      m_first->insertWidget(m_first->indexOf(m_lookAt), m_flip, 0, Qt::AlignVCenter);
    } else {
      m_first->removeWidget(m_flip);
      m_second->addWidget(m_flip, 0, Qt::AlignRight);
    }
    updateGeometry();
    if (lineChanged) {
      lineChanged();
    }
  }

  QWidget* m_box;
  QWidget* m_flip;
  QWidget* m_lookAt;
  QHBoxLayout* m_first = nullptr;
  QHBoxLayout* m_second = nullptr;
  int m_spacing;
  bool m_joined = true;
};

// A titled section of the palette: a group box; in a floating card a flat
// folding heading (mitcad#5526, PaletteSections) over the widgets, without
// a frame: folded, the section's rows hide and the card gets shorter.
// `host` is the widget that takes the section's layout; `section` names
// the folded state's setting.
struct Section {
  QWidget* box = nullptr;
  QWidget* host = nullptr;
  QToolButton* heading = nullptr; // the Floating layout's only
};

Section makeSection(const QString& title, const QString& section) {
  if (chromeStyle() != ChromeStyle::Floating) {
    auto* box = new QGroupBox(title);
    return {box, box, nullptr};
  }
  auto* box = new QWidget;
  auto* column = new QVBoxLayout(box);
  column->setContentsMargins(0, 4, 0, 0);
  column->setSpacing(4);
  auto* host = new QWidget;
  column->addWidget(host);
  QToolButton* heading = makeFoldingHeading(title, section, host);
  column->insertWidget(0, heading, 0, Qt::AlignLeft);
  return {box, host, heading};
}

QString autoConstraintTip(const QString& type) {
  if (type == QStringLiteral("equal")) {
    return QObject::tr("As long as the reference line, or the radius of the reference circle or arc");
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    return QObject::tr("The center level with the reference's center, or plumb with it, whichever it is "
                       "nearer to");
  }
  if (type == QStringLiteral("concentric")) {
    return QObject::tr("The center of the reference circle or arc");
  }
  if (type == QStringLiteral("parallel")) {
    return QObject::tr("Parallel to the reference line");
  }
  if (type == QStringLiteral("perpendicular")) {
    return QObject::tr("Perpendicular to the reference line");
  }
  return {};
}

// A check box's or radio button's indicator in the main window: a click
// there toggles it whatever the width of its label.
QPoint indicatorCenter(const QAbstractButton* button, QStyle::SubElement element) {
  QStyleOptionButton option;
  option.initFrom(button);
  option.text = button->text();
  const QRect indicator = button->style()->subElementRect(element, &option, button);
  return GlassCard::mapToHost(button, indicator.center());
}

// How a checked palette button is drawn, for UI tests (mitcad#3709):
// "outline accent yes, fill accent no, icon shown yes (icon marks 120, 118
// shown, fill #c3d2ea)". The button drawn into an image: its top edge's
// middle in the accent colour (the outline). The icon's marks: its pixels
// that stand out from the window's colour as it is drawn unchecked (line
// work, not its pale surfaces), found in the drawn button where they match
// best. The fill: the commonest colour around the icon inside the button,
// the family button's corner left out; the accent is a fill. The icon
// shows when at least half its marks stand out from that fill.
QString checkedLook(QToolButton* button, const QPalette& palette) {
  // The colours of the palette the button's style sheet was made from
  // (styleButton): the button's own palette is the style sheet's, whose
  // window colour may be transparent and read as a dark theme.
  QColor window = palette.color(QPalette::Window);
  window.setAlpha(255);
  const QColor accent = accentColor(palette);
  // Over that opaque background: a grab leaves what the button does not
  // paint transparent, and a translucent tint must count as the colour it
  // shows (an image without alpha, so that no pixel keeps the colour of a
  // nearly transparent one).
  const QPixmap shot = button->grab();
  const qreal ratio = shot.devicePixelRatio();
  QImage image(shot.size(), QImage::Format_RGB32);
  image.setDevicePixelRatio(ratio); // drawn pixel for pixel
  image.fill(window);
  {
    QPainter painter(&image);
    painter.drawPixmap(0, 0, shot);
  }
  if (image.width() < 8 || image.height() < 8) {
    return QStringLiteral("not drawn");
  }
  // The largest difference of one channel.
  const auto distance = [](QRgb a, QRgb b) {
    return std::max({std::abs(qRed(a) - qRed(b)), std::abs(qGreen(a) - qGreen(b)), std::abs(qBlue(a) - qBlue(b))});
  };
  const int middle = image.width() / 2;
  const bool outline = distance(image.pixel(middle, 0), accent.rgb()) <= 70 ||
                       distance(image.pixel(middle, 1), accent.rgb()) <= 70;
  QRect corner;
  if (const auto* family = dynamic_cast<const PaletteFamilyButton*>(button)) {
    const QRect rect = family->cornerRect();
    corner = QRect(qFloor(rect.x() * ratio), qFloor(rect.y() * ratio), qCeil(rect.width() * ratio),
                   qCeil(rect.height() * ratio));
  }
  // The icon as the button draws it (checked: its On state), and over the
  // window's colour as it shows unchecked: its marks stand out there.
  QImage icon = button->icon()
                    .pixmap(button->iconSize(), ratio, QIcon::Normal, QIcon::On)
                    .toImage()
                    .convertToFormat(QImage::Format_ARGB32);
  if (icon.isNull()) {
    return QStringLiteral("outline accent %1, no icon").arg(outline ? QStringLiteral("yes") : QStringLiteral("no"));
  }
  icon.setDevicePixelRatio(ratio);
  QImage plain(icon.size(), QImage::Format_RGB32);
  plain.setDevicePixelRatio(ratio);
  plain.fill(window);
  {
    QPainter painter(&plain);
    painter.drawImage(0, 0, icon);
  }
  QList<QPoint> marks;
  for (int y = 0; y < icon.height(); ++y) {
    for (int x = 0; x < icon.width(); ++x) {
      if (distance(plain.pixel(x, y), window.rgb()) > 60) {
        marks.append(QPoint(x, y));
      }
    }
  }
  // Where the button drew it: centred, give or take the rounding; the
  // place where its opaque marks match the drawn pixels best.
  const QPoint centred((image.width() - icon.width()) / 2, (image.height() - icon.height()) / 2);
  const int reach = qCeil(2 * ratio);
  QPoint at = centred;
  qint64 best = -1;
  for (int dy = -reach; dy <= reach; ++dy) {
    for (int dx = -reach; dx <= reach; ++dx) {
      const QPoint offset = centred + QPoint(dx, dy);
      qint64 cost = 0;
      for (const QPoint& mark : std::as_const(marks)) {
        const QPoint drawn = mark + offset;
        if (!image.rect().contains(drawn)) {
          cost += 255;
        } else if (qAlpha(icon.pixel(mark)) >= 200) {
          cost += distance(image.pixel(drawn), icon.pixel(mark));
        }
      }
      if (best < 0 || cost < best) {
        best = cost;
        at = offset;
      }
    }
  }
  // The fill: the commonest colour inside the outline where the icon
  // draws nothing.
  const int inset = qCeil(2 * ratio);
  const QRect inside = image.rect().adjusted(inset, inset, -inset, -inset);
  const QRect iconBox(at, icon.size());
  QHash<QRgb, int> counts;
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      const QPoint pixel(x, y);
      if (corner.contains(pixel) || (iconBox.contains(pixel) && qAlpha(icon.pixel(pixel - at)) >= 16)) {
        continue;
      }
      counts[image.pixel(pixel)] += 1;
    }
  }
  QRgb fill = image.pixel(middle, std::min(image.height() - 1, inset));
  int most = 0;
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    if (it.value() > most) {
      most = it.value();
      fill = it.key();
    }
  }
  qsizetype shown = 0;
  for (const QPoint& mark : std::as_const(marks)) {
    const QPoint drawn = mark + at;
    if (image.rect().contains(drawn) && distance(image.pixel(drawn), fill) > 40) {
      ++shown;
    }
  }
  const auto yesNo = [](bool value) { return value ? QStringLiteral("yes") : QStringLiteral("no"); };
  return QStringLiteral("outline accent %1, fill accent %2, icon shown %3 (icon marks %4, %5 shown, fill %6)")
      .arg(yesNo(outline), yesNo(distance(fill, accent.rgb()) <= 40), yesNo(!marks.isEmpty() && shown * 2 >= marks.size()))
      .arg(marks.size())
      .arg(shown)
      .arg(QColor::fromRgb(fill).name());
}

} // namespace

SketchPalette::SketchPalette(SketchController& controller, CommandRegistry& registry,
                             const QStringList& constraints, QWidget* parent)
    : QWidget(parent), m_c(controller), m_registry(registry) {
  setObjectName(QStringLiteral("sketchPalette"));
  auto* layout = new QVBoxLayout(this);
  if (chromeStyle() == ChromeStyle::Floating) {
    layout->setContentsMargins(4, 4, 4, 4); // the card has its own margins
  }
  m_title = new QLabel;
  m_title->setObjectName(QStringLiteral("paletteTitle"));
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("paletteStatus"));
  m_status->setWordWrap(true);
  // Conflicting constraints as a link: a click selects them (mitcad#1566).
  m_status->setOpenExternalLinks(false);
  m_status->setTextInteractionFlags(Qt::LinksAccessibleByMouse);
  connect(m_status, &QLabel::linkActivated, this, [this](const QString&) { selectConflicts(); });
  // What the sketch lies on (mitcad#4296), on the title's row after the
  // sketch's name (PlaneLine): a row of its own under the title made the
  // palette taller and pushed the Create buttons partly out of a short
  // card's sight.
  m_plane = new PlaneLine;
  m_plane->setObjectName(QStringLiteral("palettePlane"));
  m_plane->hide();
  // The settings button at the title row's right end (mitcad#5804; the
  // card settings button rule of docs/ui-conventions.md, a card without
  // Help): Preferences › Sketch, the whole page, where the sketch settings
  // the palette's rows start from are.
  m_settingsButton = new PreferencePageButton(QStringLiteral("sketch"), QT_TRANSLATE_NOOP("View", "Sketch"));
  m_settingsButton->setObjectName(QStringLiteral("paletteSettingsButton"));
  {
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 0, 0, 0);
    row->addWidget(m_title);
    row->addWidget(m_plane, 2);
    row->addWidget(m_settingsButton, 0, Qt::AlignTop | Qt::AlignRight);
    layout->addLayout(row);
    // The sketch's name after the title (mitcad#6699); the plane's line
    // takes two fifths of what the title and the button leave them.
    m_nameField = new FeatureNameField(FeatureNameField::Keys::Own, this);
    m_nameField->setObjectName(QStringLiteral("paletteSketchName"));
    m_nameField->hide();
    connect(m_nameField, &FeatureNameField::nameTyped, this, [this](const QString& text) {
      if (m_naming.typed) {
        m_naming.typed(text);
      }
    });
    connect(m_nameField, &FeatureNameField::left, this, [this] {
      if (m_naming.left) {
        m_naming.left();
      }
    });
    m_namePlace = new TitleRowField(this, row, layout, m_title, 0, m_nameField, 3);
  }
  // The status's row carries no button (mitcad#5804): Show Unconstrained
  // is the Show section's Unconstrained, a lasting highlight; the one-time
  // selection stays in the Constraints menu, the sketch's context menu and
  // the degrees of freedom badge.
  layout->addWidget(m_status);
  // The two selected points' Distance (mitcad#8214) in the empty status
  // line's place (placePair), above the solve's notices: with nothing to
  // say there the rows below stay where they are.
  m_pair = new QLabel;
  m_pair->setObjectName(QStringLiteral("palettePair"));
  m_pair->setWordWrap(true);
  m_pair->setTextFormat(Qt::RichText);
  m_pair->hide();
  layout->addWidget(m_pair);
  m_solve = new QLabel;
  m_solve->setObjectName(QStringLiteral("paletteSolveNotices"));
  m_solve->setWordWrap(true);
  m_solve->setTextFormat(Qt::RichText);
  // A notice about one constraint (mitcad#1992: one redundant only in
  // part) is a link: the pointer over it paints the constraint in the view,
  // a click selects it.
  m_solve->setOpenExternalLinks(false);
  m_solve->setTextInteractionFlags(Qt::LinksAccessibleByMouse);
  connect(m_solve, &QLabel::linkHovered, this, [this](const QString& id) {
    if (id.isEmpty()) {
      if (!m_hoveredNotice.isEmpty() && m_c.hoverAnnotation() == m_hoveredNotice) {
        m_c.setHoverAnnotation(QString());
      }
    } else if (m_c.isActive()) {
      m_c.setHoverAnnotation(id);
    }
    m_hoveredNotice = id;
    qDebug().noquote() << QStringLiteral("Palette: notice about %1 hovered")
                              .arg(id.isEmpty() ? QStringLiteral("none") : id);
  });
  connect(m_solve, &QLabel::linkActivated, this, [this](const QString& id) {
    const bool selected = m_c.selectItems(QStringList{id}, Qt::NoModifier);
    qDebug().noquote() << QStringLiteral("Palette: notice selects %1: %2")
                              .arg(id, selected ? QStringLiteral("yes") : QStringLiteral("no"));
  });
  m_solve->hide();
  layout->addWidget(m_solve);
  // The warnings under the status; a click on one selects what it is about
  // (mitcad#264).
  m_warnings = new PaletteWarnings;
  m_warnings->activated = [this](int index) { selectWarning(index); };
  // Acknowledge Warning and Show Warning Again on the sketch's own warnings
  // (mitcad#3956): through the sketch edit's own path.
  m_warnings->acknowledge = [this](bool acknowledged) { m_c.acknowledgeWarnings(acknowledged); };
  layout->addWidget(m_warnings);
  // Under a warning about linked projections that cannot follow their
  // sources: the command that tidies them (mitcad#252).
  if (chromeStyle() == ChromeStyle::Floating) {
    m_cleanUp = new CapsuleButton(tr("Clean Up Stale Projections"));
  } else {
    m_cleanUp = new QPushButton(tr("Clean Up Stale Projections"));
    m_cleanUp->setFocusPolicy(Qt::NoFocus);
  }
  m_cleanUp->setObjectName(QStringLiteral("paletteCleanUpStale"));
  m_cleanUp->setToolTip(tr("Removes, trims or unlinks projected curves that no longer match their source"));
  m_cleanUp->hide();
  // Beside it, Project Again (mitcad#1303): the projections made anew from
  // their sources, the constraints and dimensions on them carried over.
  if (chromeStyle() == ChromeStyle::Floating) {
    m_projectAgain = new CapsuleButton(tr("Project Again"));
  } else {
    m_projectAgain = new QPushButton(tr("Project Again"));
    m_projectAgain->setFocusPolicy(Qt::NoFocus);
  }
  m_projectAgain->setObjectName(QStringLiteral("paletteProjectAgain"));
  m_projectAgain->setToolTip(
      tr("Projects the source again and carries the constraints and dimensions over to the new curves"));
  m_projectAgain->hide();
  auto* repairs = new QHBoxLayout;
  repairs->setContentsMargins(0, 0, 0, 0);
  repairs->addWidget(m_projectAgain);
  repairs->addWidget(m_cleanUp);
  repairs->addStretch(1);
  layout->addLayout(repairs);
  // Under a warning about a curve that no longer follows its original
  // pieces (mitcad#4153): its settings to change, or the link to drop.
  const auto repairButton = [](const QString& text, const QString& name, const QString& tip) {
    QAbstractButton* button = nullptr;
    if (chromeStyle() == ChromeStyle::Floating) {
      button = new CapsuleButton(text);
    } else {
      auto* push = new QPushButton(text);
      push->setFocusPolicy(Qt::NoFocus);
      button = push;
    }
    button->setObjectName(name);
    button->setToolTip(tip);
    button->hide();
    return button;
  };
  m_editFit = repairButton(tr("Edit Convert to Curve"), QStringLiteral("paletteEditConvertToCurve"),
                           tr("Changes the tolerance or the other settings so that the curve fits again"));
  m_unlinkFit = repairButton(tr("Convert to Unlinked Sketch Geometry"), QStringLiteral("paletteUnlinkConvertToCurve"),
                             tr("Keeps the curve as it is; it no longer follows its original pieces"));
  auto* fitRepairs = new QHBoxLayout;
  fitRepairs->setContentsMargins(0, 0, 0, 0);
  fitRepairs->addWidget(m_editFit);
  fitRepairs->addWidget(m_unlinkFit);
  fitRepairs->addStretch(1);
  layout->addLayout(fitRepairs);
  connect(m_editFit, &QAbstractButton::clicked, this,
          [this] { repairFit(QStringLiteral("sketch.edit_convert_to_curve")); });
  connect(m_unlinkFit, &QAbstractButton::clicked, this,
          [this] { repairFit(QStringLiteral("sketch.convert_projected")); });
  CommandRegistry* commands = &registry;
  connect(m_cleanUp, &QAbstractButton::clicked, this, [commands] {
    if (QAction* action = commands->action(QStringLiteral("sketch.clean_up_stale_projections"))) {
      qDebug().noquote() << QStringLiteral("Palette: Clean Up Stale Projections from the warning");
      action->trigger();
    }
  });
  connect(m_projectAgain, &QAbstractButton::clicked, this, [commands] {
    if (QAction* action = commands->action(QStringLiteral("sketch.project_again"))) {
      qDebug().noquote() << QStringLiteral("Palette: Project Again from the warning");
      action->trigger();
    }
  });

  // The Floating layout's folding headings (mitcad#5526): a fold changes
  // the palette's height, which the Command card follows at once
  // (sectionFolded); the places are logged again for UI tests.
  const auto foldable = [this](const Section& made) {
    if (made.heading == nullptr) {
      return;
    }
    m_sectionHeadings.append(made.heading);
    connect(made.heading, &QToolButton::toggled, this, [this] {
      emit sectionFolded();
      // Once the card has been laid out again (FloatingLayout's pass).
      TestSync::singleShot(100, this, [this] { logLayout(); });
    });
  };
  // The option sections (mitcad#5804): Settings, then Show (what the view
  // draws, each box checked while it is shown), then Snap to; each a
  // folding section of its own in the Floating layout and a framed group
  // box in the Docked one, as Create and the others.
  const auto checkIn = [](QVBoxLayout* rows, const QString& text, const QString& name, const QString& tip) {
    auto* box = new QCheckBox(text);
    box->setObjectName(name);
    box->setToolTip(tip);
    box->setFocusPolicy(Qt::NoFocus);
    rows->addWidget(box);
    return box;
  };
  const auto sectionRows = [](QWidget* host) {
    auto* rows = new QVBoxLayout(host);
    if (chromeStyle() == ChromeStyle::Floating) {
      rows->setContentsMargins(0, 0, 0, 0);
      rows->setSpacing(4);
    }
    return rows;
  };
  // Boxes side by side on one row of `rows` (taken out of their own rows),
  // with `after` (a count, a button) at the row's right end.
  const auto oneRow = [](QVBoxLayout* rows, std::initializer_list<QWidget*> boxes, QWidget* after = nullptr) {
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 0, 0, 0);
    for (QWidget* box : boxes) {
      rows->removeWidget(box);
      row->addWidget(box);
    }
    row->addStretch(1);
    if (after != nullptr) {
      row->addWidget(after, 0, Qt::AlignVCenter);
    }
    rows->addLayout(row);
    return row;
  };

  // Settings: how new geometry and constraints are made, and the sketch's
  // kind and view.
  const Section options = makeSection(tr("Settings"), QStringLiteral("settings"));
  options.box->setObjectName(QStringLiteral("paletteSettings"));
  foldable(options);
  QVBoxLayout* optionLayout = sectionRows(options.host);
  // As X (mitcad#2040): with sketch curves selected it converts them and
  // shows their state, partly checked when mixed; otherwise it is the mode
  // for new geometry.
  // Its label has the command's present key in parentheses.
  m_construction = checkIn(optionLayout, constructionLabel(m_registry), QStringLiteral("paletteConstruction"),
                           tr("Selected curves become construction geometry; with none selected, new geometry does"));
  // Keep Selection (mitcad#4537, GitHub mitcad/Mitcad#1543) on
  // Construction (X)'s row, at its right: the section takes no taller a
  // row for it, so that the Create buttons below stay in sight in a
  // 1024x768 window (mitcad#1705, mitcad#2035). It is the saved setting
  // itself (Preferences › Sketch › Keep the selection after a constraint),
  // not a starting value.
  m_keepSelection = checkIn(optionLayout, tr("Keep Selection"), QStringLiteral("paletteKeepSelection"), QString());
  // Construction's key changed in Keyboard Shortcuts (mitcad#7257).
  followCommandKeys(m_registry, QStringLiteral("sketch.construction"), this, [this] {
    m_construction->setText(constructionLabel(m_registry));
    m_keepSelection->setToolTip(keepSelectionTooltip(m_registry));
  });
  m_keepSelection->setChecked(keepSelectionAfterConstraint());
  // On a row of its own where the palette with it here would be wider than
  // its view (a longer translation; fitSettingsRow, mitcad#5804).
  m_settingsRows = optionLayout;
  m_constructionRow = oneRow(optionLayout, {m_construction, m_keepSelection});
  // Project Body References as Construction (mitcad#5897, GitHub
  // mitcad/Mitcad#1834) under Construction (X)'s row: the saved setting
  // itself (Preferences › Sketch › Project body references as
  // construction), as Keep selection is. Its text is longer than the
  // palette's usual 270 px beside a box, so it wraps under itself as a
  // command panel's long check box does (WrappedCheckText,
  // docs/ui-conventions.md): the palette is not widened and the text not
  // cut; a click on the text toggles the box.
  {
    const QString text = tr("Project Body References as Construction");
    const QString tip =
        tr("Edges a snap, dimension or constraint projects from a body become construction, bounding no profile");
    auto* line = new QWidget;
    line->setObjectName(QStringLiteral("paletteBodyReferenceConstructionRow"));
    auto* lineLayout = new QHBoxLayout(line);
    lineLayout->setContentsMargins(0, 0, 0, 0);
    m_bodyConstruction = new QCheckBox;
    m_bodyConstruction->setObjectName(QStringLiteral("paletteBodyReferenceConstruction"));
    m_bodyConstruction->setToolTip(tip);
    m_bodyConstruction->setAccessibleName(text);
    m_bodyConstruction->setFocusPolicy(Qt::NoFocus);
    m_bodyConstruction->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    m_bodyConstruction->setChecked(projectBodyReferencesAsConstruction());
    lineLayout->setSpacing(
        m_bodyConstruction->style()->pixelMetric(QStyle::PM_CheckBoxLabelSpacing, nullptr, m_bodyConstruction));
    auto* boxColumn = new QVBoxLayout;
    boxColumn->setContentsMargins(0, 0, 0, 0);
    boxColumn->setSpacing(0);
    boxColumn->addWidget(m_bodyConstruction, 0, Qt::AlignTop);
    auto* label = new FittedCheckText(text, m_bodyConstruction, boxColumn);
    // The palette gets higher or lower: the Command card follows it, as
    // when a section folds.
    label->heightChanged = [this] { TestSync::singleShot(0, this, [this] { emit sectionFolded(); }); };
    label->setObjectName(QStringLiteral("paletteBodyReferenceConstructionText"));
    label->setToolTip(tip);
    label->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Preferred);
    m_bodyConstructionText = label;
    lineLayout->addLayout(boxColumn);
    lineLayout->addWidget(label, 1);
    optionLayout->addWidget(line);
  }
  // Turns the sketch into a 3D sketch in place (mitcad#1544): checking it
  // converts at once, one undo step; Undo is the way back.
  m_spatial = checkIn(optionLayout, tr("3D Sketch"), QStringLiteral("palette3dSketch"), QString());
  connect(m_spatial, &QCheckBox::clicked, this, [this](bool on) {
    {
      // It shows the sketch's kind: checked only once the conversion is
      // made (the 3D Sketch Palette then takes the palette's place).
      const QSignalBlocker block(m_spatial);
      m_spatial->setChecked(false);
    }
    if (on) {
      qDebug().noquote() << QStringLiteral("Palette: 3D Sketch checked for %1").arg(m_c.uid());
      emit convertTo3dRequested();
    }
  });
  const auto rowButton = [](const QString& text) -> QAbstractButton* {
    if (chromeStyle() == ChromeStyle::Floating) {
      return new CapsuleButton(text);
    }
    auto* button = new QPushButton(text);
    button->setFocusPolicy(Qt::NoFocus);
    return button;
  };
  QAbstractButton* lookAt = rowButton(tr("Look At"));
  lookAt->setToolTip(tr("Look straight at the sketch plane"));
  m_lookAt = lookAt;
  // Flip Sketch (mitcad#6971, GitHub mitcad/Mitcad#1980): Redefine Sketch
  // Plane's Flip for the open sketch in one click, then Look At from its
  // new side; its tooltip is that Flip's (refreshFlip).
  m_flip = rowButton(tr("Flip Sketch"));
  m_flip->setObjectName(QStringLiteral("paletteFlipSketch"));
  // Both on the 3D Sketch box's row, Look At at its right end (mitcad#1705).
  {
    optionLayout->removeWidget(m_spatial);
    auto* row = new FlipRow(m_spatial, m_flip, lookAt, optionLayout->spacing());
    // The palette gets higher or lower: the Command card follows it, and
    // the places are logged again for UI tests.
    row->lineChanged = [this] {
      TestSync::singleShot(0, this, [this] { emit sectionFolded(); });
      TestSync::singleShot(100, this, [this] { logLayout(); });
    };
    optionLayout->addWidget(row);
  }
  layout->addWidget(options.box);

  // Show (mitcad#5804): what the view draws while the sketch is edited.
  // Every box reads checked = shown, without the "Show" of before; the
  // accessible names keep the whole phrase.
  const Section showBox = makeSection(tr("Show"), QStringLiteral("show"));
  showBox.box->setObjectName(QStringLiteral("paletteShow"));
  foldable(showBox);
  QVBoxLayout* showLayout = sectionRows(showBox.host);
  m_dimensions = checkIn(showLayout, tr("Dimensions"), QStringLiteral("paletteDimensions"),
                         tr("Draw the sketch's dimensions"));
  m_dimensions->setAccessibleName(tr("Show dimensions"));
  // Axes (mitcad#4352, GitHub mitcad/Mitcad#1503) on Dimensions' row. Off,
  // the sketch's x and y lines are left out; the origin stays drawn. It
  // holds in every window and is saved for the next start (mitcad#4630).
  m_axes = checkIn(showLayout, tr("Axes"), QStringLiteral("paletteAxes"),
                   tr("Draw the sketch's X and Y axes; hidden axes still snap and show under the pointer"));
  m_axes->setAccessibleName(tr("Show axes"));
  oneRow(showLayout, {m_dimensions, m_axes});
  m_constraints = checkIn(showLayout, tr("Constraints"), QStringLiteral("paletteConstraints"),
                          tr("Draw the constraints' symbols"));
  m_constraints->setAccessibleName(tr("Show constraints"));
  // The symbol filter on its row (mitcad#3239).
  {
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 0, 0, 0);
    showLayout->removeWidget(m_constraints);
    row->addWidget(m_constraints);
    addSymbolFilter(row);
    row->addStretch(1);
    showLayout->addLayout(row);
  }
  // Off, the points are drawn only under the pointer and when selected
  // (mitcad#1705); the finished sketches shown and 3D sketches follow it
  // too (mitcad#1764). It starts from Preferences › Sketch › Show sketch
  // points and holds for the rest of the session (mitcad#3625).
  m_points = checkIn(showLayout, tr("Points"), QStringLiteral("palettePoints"),
                     tr("Draw the end, center and sketch points; hidden points still snap and show under the "
                        "pointer"));
  m_points->setAccessibleName(tr("Show points"));
  // Profiles on Points' row. Each sketch opens with it as Preferences ›
  // Sketch › Show profiles when a sketch opens says (mitcad#1670), which
  // the title row's settings button reaches (mitcad#5804).
  m_profiles = checkIn(showLayout, tr("Profiles"), QStringLiteral("paletteProfiles"),
                       tr("Shade the closed regions, which Extrude and Revolve take"));
  m_profiles->setAccessibleName(tr("Show profiles"));
  oneRow(showLayout, {m_points, m_profiles});
  // Open Ends (mitcad#5753, GitHub mitcad/Mitcad#1810) after Profiles: the
  // profile curves' ends that meet nothing, each marked in the view, and
  // how many are left at the row's right while it is checked (zero too).
  // The model lists the joins where a closed outline is lost to the regions
  // with them (mitcad#7298): marked and counted the same.
  // The ends that touch a curve but are not attached get a circle in the
  // view and are not counted (mitcad#7657).
  // As it was last set, off at first (mitcad#6296); it repairs nothing.
  m_openEnds = checkIn(showLayout, tr("Open Ends"), QStringLiteral("paletteOpenEnds"),
                       tr("Mark curve ends that meet no other curve or only touch one, and joins where a "
                          "closed outline breaks"));
  m_openEnds->setAccessibleName(tr("Show open ends"));
  m_openEndsCount = new QLabel;
  m_openEndsCount->setObjectName(QStringLiteral("paletteOpenEndsCount"));
  m_openEndsCount->setVisible(false);
  oneRow(showLayout, {m_openEnds}, m_openEndsCount);
  // Unconstrained (mitcad#5804; the status row's Show Unconstrained button
  // before, mitcad#2026): while checked, what is not fully constrained
  // stays highlighted, following the constraints, without being selected;
  // free points only while Points is on. Off as each edit starts.
  m_unconstrained = checkIn(showLayout, tr("Unconstrained"), QStringLiteral("paletteShowUnconstrained"),
                            tr("Highlight the curves and points that are not fully constrained"));
  m_unconstrained->setAccessibleName(tr("Show unconstrained geometry"));
  // Bodies (was Hide Bodies, mitcad#3236, GitHub mitcad/Mitcad#970) on
  // Unconstrained's row: the same choice as Hide/Show Bodies' key (V) and
  // the sketch's menu, for this edit only; checked unless the bodies are
  // hidden (faded bodies are shown).
  m_showBodies = checkIn(showLayout, tr("Bodies"), QStringLiteral("paletteShowBodies"),
                         tr("Show the bodies while you sketch, as Hide/Show Bodies does"));
  m_showBodies->setAccessibleName(tr("Show bodies"));
  oneRow(showLayout, {m_unconstrained, m_showBodies});
  // Above Sketch (was Hide Above Sketch): cleared, the bodies are cut at
  // the sketch plane and what is in front of it is hidden.
  m_showAbove = checkIn(showLayout, tr("Above Sketch"), QStringLiteral("paletteShowAbove"),
                        tr("Show what is in front of the sketch plane; cleared, the bodies are cut at the plane"));
  m_showAbove->setAccessibleName(tr("Show above sketch"));
  layout->addWidget(showBox.box);

  // Snap to (mitcad#5804; a row of the settings before, mitcad#2035): what
  // a drawn point snaps to besides the sketch's geometry.
  const Section snapBox = makeSection(tr("Snap to"), QStringLiteral("snapTo"));
  snapBox.box->setObjectName(QStringLiteral("paletteSnapTo"));
  foldable(snapBox);
  QVBoxLayout* snapLayout = sectionRows(snapBox.host);
  m_grid = checkIn(snapLayout, tr("Grid"), QStringLiteral("paletteGrid"),
                   tr("Points that snap to nothing else snap to a grid that follows the zoom"));
  // Lines acquired by resting the pointer on them (mitcad#2035).
  // The two tooltips say how the two differ (mitcad#5755, GitHub
  // mitcad/Mitcad#1808): a line continued along its slope, a point
  // followed horizontally or vertically; each box stays on its own.
  m_extensions = checkIn(snapLayout, tr("Line Extensions"), QStringLiteral("paletteExtensions"),
                         tr("Rest the pointer on a line to continue it along its slope beyond its ends"));
  oneRow(snapLayout, {m_grid, m_extensions});
  // Points acquired by resting the pointer on them (mitcad#4282, GitHub
  // mitcad/Mitcad#1438), on by default and kept per user; the midpoints of
  // lines and arcs too (mitcad#5755).
  m_alignment = checkIn(snapLayout, tr("Point Alignment"), QStringLiteral("paletteAlignment"),
                        tr("Rest the pointer on a point or a line's or arc's midpoint to follow it horizontally or "
                           "vertically"));
  // Each box keeps its whole name for screen readers.
  m_grid->setAccessibleName(tr("Snap to grid"));
  m_extensions->setAccessibleName(tr("Snap to line extensions"));
  m_alignment->setAccessibleName(tr("Snap to point alignment"));
  layout->addWidget(snapBox.box);

  connect(m_construction, &QCheckBox::clicked, this, [this](bool on) {
    if (m_c.selectedConstruction() != SketchController::SelectedConstruction::NoCurves) {
      // The selection converted as X does, one undo step; the mode for new
      // geometry stays.
      qDebug().noquote() << QStringLiteral("Palette: Construction (X) clicked for the selected curves");
      m_c.toggleConstruction();
    } else {
      m_c.setConstruction(on);
    }
    // A click never leaves the box partly checked: it shows the state again.
    refreshConstruction();
  });
  // Keep Selection (mitcad#4537): saved at once, so that the open sketch's
  // next constraint follows it; every palette and Preferences › Sketch
  // show the change (keepSelectionChanged).
  connect(m_keepSelection, &QCheckBox::clicked, this, [](bool on) {
    qDebug().noquote() << QStringLiteral("Palette: Keep selection %1").arg(on ? QStringLiteral("checked")
                                                                             : QStringLiteral("unchecked"));
    saveKeepSelectionAfterConstraint(on);
  });
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::keepSelectionChanged, this,
          [this](bool on) {
            const QSignalBlocker block(m_keepSelection);
            m_keepSelection->setChecked(on);
          });
  // Project Body References as Construction (mitcad#5897): saved at once,
  // off by default, so that the open sketch's next action follows it;
  // every palette and Preferences › Sketch show the change
  // (bodyReferenceConstructionChanged).
  connect(m_bodyConstruction, &QCheckBox::clicked, this, [](bool on) {
    qDebug().noquote() << QStringLiteral("Palette: Project Body References as Construction %1")
                              .arg(on ? QStringLiteral("checked") : QStringLiteral("unchecked"));
    saveProjectBodyReferencesAsConstruction(on);
  });
  connect(&SketchPreferenceNotifier::instance(), &SketchPreferenceNotifier::bodyReferenceConstructionChanged, this,
          [this](bool on) {
            const QSignalBlocker block(m_bodyConstruction);
            m_bodyConstruction->setChecked(on);
          });
  connect(m_grid, &QCheckBox::toggled, &m_c, &SketchController::setGridSnap);
  connect(m_extensions, &QCheckBox::toggled, &m_c, &SketchController::setExtensionSnap);
  connect(m_alignment, &QCheckBox::toggled, &m_c, &SketchController::setPointAlignment);
  connect(m_dimensions, &QCheckBox::toggled, &m_c, &SketchController::setShowDimensions);
  connect(m_constraints, &QCheckBox::toggled, &m_c, &SketchController::setShowConstraints);
  connect(m_points, &QCheckBox::toggled, &m_c, &SketchController::setShowPoints);
  connect(m_axes, &QCheckBox::toggled, &m_c, &SketchController::setShowAxes);
  connect(m_profiles, &QCheckBox::toggled, &m_c, &SketchController::setShowProfiles);
  connect(m_openEnds, &QCheckBox::toggled, &m_c, &SketchController::setShowOpenEnds);
  connect(m_unconstrained, &QCheckBox::toggled, &m_c, [this](bool on) {
    qDebug().noquote() << QStringLiteral("Palette: Unconstrained %1").arg(on ? QStringLiteral("checked")
                                                                            : QStringLiteral("unchecked"));
    m_c.setShowUnconstrained(on);
  });
  connect(m_showAbove, &QCheckBox::toggled, &m_c, [this](bool on) { m_c.setHideAbove(!on); });
  connect(m_showBodies, &QCheckBox::toggled, &m_c, [this](bool on) {
    qDebug().noquote() << QStringLiteral("Palette: Bodies %1").arg(on ? QStringLiteral("checked")
                                                                     : QStringLiteral("unchecked"));
    if (!on) {
      m_c.setBodyLook(SketchController::BodyLook::Hidden);
    } else if (m_c.bodiesHidden()) {
      m_c.setBodyLook(SketchController::BodyLook::Usual);
    }
  });
  connect(lookAt, &QAbstractButton::clicked, &m_c, &SketchController::lookAt);
  connect(m_flip, &QAbstractButton::clicked, &m_c, &SketchController::flipSketch);

  // The sketch tools as the Sketch toolbar groups them (mitcad#1027,
  // mitcad#3202): Create, then Modify, above the constraints, each in rows
  // of seven, made as the palette opens (chooseCreateTools). The sections'
  // grids are alike, so that their columns line up and all fit the
  // palette's width.
  const auto buttonGrid = [](QWidget* host) {
    auto* made = new QGridLayout(host);
    if (chromeStyle() == ChromeStyle::Floating) {
      made->setContentsMargins(0, 0, 0, 0);
    }
    made->setHorizontalSpacing(2);
    made->setVerticalSpacing(2);
    return made;
  };
  const Section createBox = makeSection(tr("Create"), QStringLiteral("create"));
  createBox.box->setObjectName(QStringLiteral("paletteCreate"));
  m_createSection = createBox.box;
  foldable(createBox);
  m_createGrid = buttonGrid(createBox.host);
  layout->addWidget(createBox.box);
  const Section modifyBox = makeSection(tr("Modify"), QStringLiteral("modify"));
  modifyBox.box->setObjectName(QStringLiteral("paletteModify"));
  m_modifySection = modifyBox.box;
  foldable(modifyBox);
  m_modifyGrid = buttonGrid(modifyBox.host);
  layout->addWidget(modifyBox.box);

  const Section constraintBox = makeSection(tr("Constraints"), QStringLiteral("constraints"));
  constraintBox.box->setObjectName(QStringLiteral("paletteConstraintSection"));
  m_constraintSection = constraintBox.box;
  foldable(constraintBox);
  QGridLayout* grid = buttonGrid(constraintBox.host);
  m_constraintGrid = grid;
  int index = 0;
  for (const QString& id : constraints) {
    QToolButton* button = commandButton(id, QStringLiteral("palette_") + id);
    if (button == nullptr) {
      continue;
    }
    // Seven to a row: the 13 constraints on two rows (mitcad#1027).
    grid->addWidget(button, index / kPaletteCreateColumns, index % kPaletteCreateColumns);
    m_constraintButtons.append(button);
    m_constraintIds.append(id);
    ++index;
  }
  layout->addWidget(constraintBox.box);

  // The tool families' variants (mitcad#3202): the family buttons follow
  // the chosen ones. Remember variants and Share variants with toolbar are
  // in Preferences › Sketch (mitcad#5804).
  connect(&ToolVariants::instance(), &ToolVariants::chosenChanged, this, &SketchPalette::applyFamilyVariant);

  // Auto constraints while drawing (mitcad#189): shown once the drawing
  // tool has drawn an entity; the choices hold for the tool's next ones.
  const QString autoTitle = tr("Auto constraint");
  const Section autoBox = makeSection(autoTitle, QStringLiteral("autoConstraint"));
  m_autoSection = autoBox.box;
  m_autoSection->setObjectName(QStringLiteral("paletteAutoConstraint"));
  m_autoSection->setAccessibleName(autoTitle);
  foldable(autoBox);
  auto* autoLayout = new QVBoxLayout(autoBox.host);
  if (chromeStyle() == ChromeStyle::Floating) {
    autoLayout->setContentsMargins(0, 0, 0, 0);
    autoLayout->setSpacing(4);
  }
  const auto radio = [autoLayout](const QString& text, const QString& name, const QString& tip) {
    auto* button = new QRadioButton(text);
    button->setObjectName(name);
    button->setToolTip(tip);
    button->setFocusPolicy(Qt::NoFocus);
    autoLayout->addWidget(button);
    return button;
  };
  m_autoFirst = radio(tr("Link to first"), QStringLiteral("paletteAutoFirst"),
                      tr("Constrain each new entity to the first one this tool drew"));
  m_autoLast = radio(tr("Link to last"), QStringLiteral("paletteAutoLast"),
                     tr("Constrain each new entity to the one this tool drew just before it"));
  auto* links = new QButtonGroup(this);
  links->setExclusive(true);
  links->addButton(m_autoFirst);
  links->addButton(m_autoLast);
  m_autoLast->setChecked(true);
  for (const QString& type : autoConstraintTypes()) {
    auto* box = new QCheckBox(autoConstraintLabel(type));
    box->setObjectName(QStringLiteral("paletteAuto_") + type);
    box->setToolTip(autoConstraintTip(type));
    box->setFocusPolicy(Qt::NoFocus);
    autoLayout->addWidget(box);
    m_autoChecks.insert(type, box);
    connect(box, &QCheckBox::toggled, this, [this, type](bool on) { m_c.setAutoConstraint(type, on); });
  }
  connect(m_autoFirst, &QRadioButton::toggled, this, [this](bool on) {
    if (on) {
      m_c.setAutoLink(AutoConstraintSession::Link::First);
    }
  });
  connect(m_autoLast, &QRadioButton::toggled, this, [this](bool on) {
    if (on) {
      m_c.setAutoLink(AutoConstraintSession::Link::Last);
    }
  });
  // The pointer over the section highlights the reference.
  m_autoSection->installEventFilter(this);
  m_autoSection->hide();
  m_autoLogged = QStringLiteral("hidden");
  layout->addWidget(m_autoSection);
  connect(&m_c, &SketchController::autoConstraintsChanged, this, &SketchPalette::refreshAuto);

  // No tool row (mitcad#5804): the hint line names the running tool and
  // ends with how Esc and Enter act (withToolKeys).

  // Finish Sketch and Cancel Sketch (mitcad#2225).
  m_finishButtons = finishButtons(registry, QStringLiteral("palette"), m_finish, m_cancel);
  if (m_finishButtons != nullptr) {
    layout->addWidget(m_finishButtons, 0, Qt::AlignRight);
  }
  layout->addStretch();

  connect(&m_c, &SketchController::changed, this, &SketchPalette::refresh);
  connect(&m_c, &SketchController::optionsChanged, this, &SketchPalette::refresh);
  // The Construction (X) box shows the selection's state (mitcad#2040).
  connect(&m_c, &SketchController::viewRefreshed, this, &SketchPalette::refreshConstruction);
  connect(&m_c, &SketchController::toolChanged, this, [this] {
    refreshSpatial();
    refreshConstruction(); // a running tool takes the mode for new geometry
  });
  refresh();
}

QWidget* SketchPalette::takeFinish() {
  if (m_finishButtons != nullptr) {
    layout()->removeWidget(m_finishButtons);
  }
  return m_finishButtons;
}

namespace {

// Logs the room between Finish Sketch and Cancel Sketch as they are laid
// out (mitcad#4622), for the UI tests: "Sketch footer palette gap 12"
// (the box's prefix), again when it changes (another width, a scaled
// font). Measured from the buttons' own geometries, whichever comes first
// in the platform's order.
class FinishGapLog : public QObject {
public:
  FinishGapLog(QDialogButtonBox* box, QToolButton* finish, QToolButton* cancel, QString prefix)
      : QObject(box), m_finish(finish), m_cancel(cancel), m_prefix(std::move(prefix)) {
    m_finish->installEventFilter(this);
    m_cancel->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::Move:
    case QEvent::Resize:
    case QEvent::Show:
      TestSync::singleShot(0, this, [this] { log(); });
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void log() {
    if (!m_finish->isVisible() || !m_cancel->isVisible()) {
      return;
    }
    const QRect finish = m_finish->geometry();
    const QRect cancel = m_cancel->geometry();
    const int gap = finish.left() < cancel.left() ? cancel.left() - finish.right() - 1
                                                 : finish.left() - cancel.right() - 1;
    if (gap != m_logged) {
      m_logged = gap;
      qDebug().noquote() << QStringLiteral("Sketch footer %1 gap %2").arg(m_prefix).arg(gap);
    }
  }

  QToolButton* m_finish;
  QToolButton* m_cancel;
  QString m_prefix;
  int m_logged = -1;
};

} // namespace

QDialogButtonBox* finishButtons(CommandRegistry& registry, const QString& prefix, QToolButton*& finish,
                                QToolButton*& cancel) {
  finish = nullptr;
  cancel = nullptr;
  QAction* finishAction = registry.action(QStringLiteral("sketch.finish"));
  if (finishAction == nullptr) {
    return nullptr;
  }
  const auto button = [](QAction* action, bool prominent) {
    QToolButton* made = nullptr;
    if (chromeStyle() == ChromeStyle::Floating) {
      made = new CapsuleButton(action->text(), prominent);
      made->setDefaultAction(action); // text and state follow the action
      made->setToolButtonStyle(Qt::ToolButtonTextOnly);
    } else {
      made = new QToolButton;
      made->setDefaultAction(action);
      made->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
      made->setFocusPolicy(Qt::NoFocus);
    }
    return made;
  };
  auto* box = new QDialogButtonBox;
  box->setObjectName(prefix + QStringLiteral("FinishButtons"));
  finish = button(finishAction, true);
  finish->setObjectName(prefix + QStringLiteral("Finish"));
  box->addButton(finish, QDialogButtonBox::AcceptRole);
  if (QAction* cancelAction = registry.action(QStringLiteral("sketch.cancel"))) {
    cancel = button(cancelAction, false);
    cancel->setObjectName(prefix + QStringLiteral("Cancel"));
    box->addButton(cancel, QDialogButtonBox::RejectRole);
    // Kept apart (mitcad#4622, docs/ui-conventions.md "Spacing"): the
    // footer's one row, its roles and the platform's order as before, with
    // 12 px between the two instead of the row spacing, so that a click
    // meant for Finish Sketch does not land on Cancel Sketch. The box's
    // own layout keeps the spacing as it lays the buttons out again.
    if (QLayout* row = box->layout()) {
      row->setSpacing(uiRoomSize(kKeptApartGap));
    }
    new FinishGapLog(box, finish, cancel, prefix);
  }
  return box;
}

QToolButton* SketchPalette::commandButton(const QString& id, const QString& name) const {
  QAction* action = m_registry.action(id);
  if (action == nullptr) {
    return nullptr;
  }
  auto* button = new QToolButton;
  // The action's icon, tooltip (with its shortcut, as the ribbon's) and
  // enabled and checked states (the tool on, mitcad#1027).
  button->setDefaultAction(action);
  button->setFocusPolicy(Qt::NoFocus);
  setUpButton(button);
  button->setObjectName(name);
  return button;
}

void SketchPalette::setUpButton(QToolButton* button) const {
  button->setIconSize(uiIconSize(22, 22));
  button->setAutoRaise(true);
  if (chromeStyle() == ChromeStyle::Floating) {
    const Qt::FocusPolicy focus = button->focusPolicy();
    setFlatCardButton(button);
    button->setFocusPolicy(focus); // a family button keeps Tab's focus
    // Around its icon at this run's Icon size (mitcad#1846: a fixed 34 px
    // cut the 44 px icon at 200 %).
    button->setFixedSize(uiIconSize(34, 34));
  } else {
    // Docked (mitcad#3709): the same look, not the platform style's
    // checked state, which may fill the button in the accent colour of the
    // icons' strokes and hide the icon. At least as large as a platform
    // style's tool button around this icon.
    button->setMinimumSize(uiIconSize(28, 28));
  }
  styleButton(button);
  // For UI tests (mitcad#3709): how the button looks as its tool comes on.
  connect(button, &QToolButton::toggled, this, [this, button](bool on) {
    if (on && button->isVisible()) {
      qDebug().noquote() << QStringLiteral("Palette %1 checked look: %2")
                                .arg(button->objectName(), checkedLook(button, palette()));
    }
  });
}

QToolButton* SketchPalette::familyButton(const QString& group, const QString& family, const QStringList& variants,
                                         const QString& primary) {
  const QString path = QStringLiteral("SKETCH/%1/%2").arg(group, family);
  auto* button = new PaletteFamilyButton;
  QString name = family;
  name.remove(QLatin1Char(' '));
  button->setObjectName(QStringLiteral("paletteFamily_") + name);
  const QString title = subgroupDisplayName(family);
  // The variants' menu: an entry of its own for each, so that a choice here
  // is told apart from the command run elsewhere (a shortcut, the
  // toolbar's menus), with the command's text, icon, state and tooltip.
  auto* menu = new QMenu(title, button);
  menu->setObjectName(QStringLiteral("paletteFamilyMenu_") + name);
  menu->setToolTipsVisible(true);
  for (const QString& id : variants) {
    QAction* command = m_registry.action(id);
    if (command == nullptr) {
      continue;
    }
    QAction* entry = menu->addAction(command->icon(), command->text());
    entry->setData(id);
    entry->setToolTip(command->toolTip());
    connect(entry, &QAction::triggered, this, [this, path, id] {
      QAction* chosen = m_registry.action(id);
      if (chosen == nullptr || !chosen->isEnabled()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Palette family %1 chosen: %2")
                                .arg(path.section(QLatin1Char('/'), -1), paletteToolName(id));
      // The family shows it first, then it starts: its checked state is
      // the button's.
      ToolVariants::instance().choose(path, id);
      chosen->trigger();
    });
  }
  connect(menu, &QMenu::aboutToShow, menu, [this, menu, button, path] {
    // The entries as the commands are now.
    QStringList entries;
    for (QAction* entry : menu->actions()) {
      const QAction* command = m_registry.action(entry->data().toString());
      if (command == nullptr) {
        continue;
      }
      entry->setEnabled(command->isEnabled());
      entry->setCheckable(command->isCheckable());
      entry->setChecked(command->isChecked());
      entry->setIcon(command->icon());
      entry->setText(command->text());
      entries << command->text();
    }
    // "Palette family menu Lines (hover): Line | Midpoint Line", for UI
    // tests; how it opened: click, hover, key or press.
    qDebug().noquote() << QStringLiteral("Palette family menu %1 (%2): %3")
                              .arg(path.section(QLatin1Char('/'), -1), button->openedBy(),
                                   entries.join(QStringLiteral(" | ")));
  });
  connect(menu, &QMenu::aboutToHide, menu, [path] {
    qDebug().noquote() << QStringLiteral("Palette family menu %1 closed").arg(path.section(QLatin1Char('/'), -1));
  });
  button->setMenu(menu);
  setUpButton(button);
  // Its corner's place logged again whenever the button moves in the window
  // (mitcad#3403): rows that show above it after the palette's places were
  // logged (the solve's notices, a hint) move it, and a UI test rests the
  // pointer on the corner where the log says. The click places too
  // (mitcad#3785, logCreatePlaces).
  new PlaceWatcher(button, [this] { logCreatePlaces(); });
  Family entry;
  entry.button = button;
  entry.primary = primary;
  entry.variants = variants;
  m_families.insert(path, entry);
  applyFamilyVariant(path);
  // The tool on shows checked, whichever variant it is.
  connect(button, &QToolButton::toggled, this, [button](bool on) {
    const QAction* action = button->defaultAction();
    if (on && action != nullptr) {
      qDebug().noquote() << QStringLiteral("Palette create checked: %1")
                                .arg(paletteToolName(action->objectName().mid(QStringLiteral("command_").size())));
    }
  });
  return button;
}

void SketchPalette::applyFamilyVariant(const QString& path) {
  const auto family = m_families.find(path);
  if (family == m_families.end()) {
    return;
  }
  QString wanted = ToolVariants::instance().chosen(path);
  if (!family->variants.contains(wanted) || m_registry.action(wanted) == nullptr) {
    wanted = family->primary; // the layout's default
  }
  if (wanted == family->shown) {
    return;
  }
  auto* button = static_cast<PaletteFamilyButton*>(family->button);
  QAction* action = m_registry.action(wanted);
  button->setVariant(action);
  const QString name = path.section(QLatin1Char('/'), -1);
  // Its name and that the menu has the others, for screen readers.
  button->setAccessibleName(action->text());
  button->setAccessibleDescription(tr("%1; its corner opens %2").arg(action->text(), subgroupDisplayName(name)));
  family->shown = wanted;
  qDebug().noquote() << QStringLiteral("Palette family %1: %2").arg(name, paletteToolName(wanted));
}

QString SketchPalette::familyVariant(const QString& family) const {
  for (auto it = m_families.cbegin(); it != m_families.cend(); ++it) {
    if (it.key().section(QLatin1Char('/'), -1) == family) {
      return it.value().shown;
    }
  }
  return {};
}

void SketchPalette::styleButton(QToolButton* button) const {
#ifdef MITCAD_MAC_UI
  Q_UNUSED(button);
#else
  // The card's flat button (setFlatCardButton), checked as the ribbon's
  // are: tinted and outlined in the accent colour (mitcad#1027: the tool
  // on), never filled (docs/ui-conventions.md, a checked toggle). Set
  // again when the palette changes (changeEvent). Both layouts
  // (mitcad#3709): a platform style's checked look filled the Docked
  // palette's buttons in the accent, the colour of the icons' strokes.
  const QColor accent = accentColor(palette());
  // Hover and pressed: the Floating card's grey tints; Docked, the States
  // table's, the text colour at about 8 % and 14 %.
  QString hover = QStringLiteral("rgba(128, 128, 128, 40)");
  QString pressed = QStringLiteral("rgba(128, 128, 128, 80)");
  if (chromeStyle() != ChromeStyle::Floating) {
    const QColor text = palette().color(QPalette::ButtonText);
    const auto tint = [&text](int alpha) {
      return QStringLiteral("rgba(%1, %2, %3, %4)").arg(text.red()).arg(text.green()).arg(text.blue()).arg(alpha);
    };
    hover = tint(20);
    pressed = tint(36);
  }
  button->setStyleSheet(QStringLiteral(
      "QToolButton { border: none; background: transparent; border-radius: 6px; padding: 2px; }"
      "QToolButton:hover { background: %1; }"
      "QToolButton:pressed { background: %2; }"
      "QToolButton:checked { border: 1px solid %3; background: rgba(%4, %5, %6, 51); padding: 1px; }"
      "QToolButton:disabled { background: transparent; }")
                            .arg(hover, pressed, accent.name())
                            .arg(accent.red())
                            .arg(accent.green())
                            .arg(accent.blue()));
#endif
}

bool SketchPalette::isCreateTool(const CommandDef& def) {
  // A tool of the SKETCH tab's CREATE or MODIFY group in the default
  // layout (mitcad#1951).
  const LayoutPlace home = defaultHome(def.id);
  return home.tab == QStringLiteral("SKETCH") && def.mode == CommandDef::Mode::Sketch &&
         def.kind != CommandDef::Kind::Action &&
         (home.group == QStringLiteral("CREATE") || home.group == QStringLiteral("MODIFY"));
}

namespace {

// A place's command ids in its menu's order, a submenu's where it is.
void appendCommands(const std::vector<LayoutEntry>& entries, QStringList* ids) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Command) {
      ids->append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      appendCommands(entry.entries, ids);
    }
  }
}

} // namespace

QStringList SketchPalette::createCandidates(const CommandRegistry& registry) {
  static const QStringList groups = {QStringLiteral("CREATE"), QStringLiteral("MODIFY")};
  QStringList ids;
  for (const QString& group : groups) {
    // As the ribbon's group menu orders them (the default layout).
    const LayoutGroup* entries = CommandLayoutStore::instance().defaults().group(QStringLiteral("SKETCH"), group);
    if (entries == nullptr) {
      continue;
    }
    QStringList placed;
    appendCommands(entries->entries, &placed);
    for (const QString& id : std::as_const(placed)) {
      const CommandDef* def = registry.find(id);
      if (def != nullptr && def->id == id && !ids.contains(id) && isCreateTool(*def) && registry.action(id) != nullptr) {
        ids.append(id);
      }
    }
  }
  return ids;
}

namespace {

// The Sketch toolbar's Create and Modify groups as the default layout has
// them (mitcad#3202): each top-level entry's commands that can be in the
// palette (`accept`), a submenu's with its first command marked as a
// button.
QList<PaletteGroup> toolGroups(const std::function<bool(const QString&)>& accept) {
  static const QStringList groups = {QStringLiteral("CREATE"), QStringLiteral("MODIFY")};
  QList<PaletteGroup> result;
  for (const QString& name : groups) {
    PaletteGroup group;
    group.group = name;
    const LayoutGroup* entries = CommandLayoutStore::instance().defaults().group(QStringLiteral("SKETCH"), name);
    if (entries == nullptr) {
      continue;
    }
    for (const LayoutEntry& entry : entries->entries) {
      PaletteGroupEntry item;
      if (entry.kind == LayoutEntry::Kind::Command) {
        if (accept(entry.id)) {
          item.ids.append(entry.id);
          if (entry.button) {
            item.button = entry.id;
          }
        }
      } else if (entry.kind == LayoutEntry::Kind::Submenu) {
        item.family = entry.id;
        QStringList placed;
        appendCommands(entry.entries, &placed);
        for (const LayoutEntry& child : entry.entries) {
          if (child.kind == LayoutEntry::Kind::Command && child.button && item.button.isEmpty() && accept(child.id)) {
            item.button = child.id;
          }
        }
        for (const QString& id : std::as_const(placed)) {
          if (accept(id)) {
            item.ids.append(id);
          }
        }
      }
      if (!item.ids.isEmpty()) {
        group.entries.append(item);
      }
    }
    result.append(group);
  }
  return result;
}

} // namespace

void SketchPalette::chooseCreateTools(const QStringList& pinned) {
  const auto accept = [this](const QString& id) {
    const CommandDef* def = m_registry.find(id);
    return def != nullptr && def->id == id && isCreateTool(*def) && m_registry.action(id) != nullptr;
  };
  const PaletteToolPlan plan = planPaletteTools(toolGroups(accept), pinned, paletteToolCounts());
  const QStringList ids = plan.ids();
  QStringList names;
  for (const QString& id : ids) {
    names.append(paletteToolName(id));
  }
  // "Palette create tools: line, point, rectangle, … (defaults)", for UI
  // tests: both sections' buttons, a family by its layout default.
  qDebug().noquote() << QStringLiteral("Palette create tools: %1 (%2)")
                            .arg(names.join(QStringLiteral(", ")),
                                 plan.quick.fromCounts ? QStringLiteral("counts") : QStringLiteral("defaults"));
  // "Palette sections: Create: Lines, point, … | Modify: fillet, trim, …"
  // (mitcad#3202), a family by its name, for UI tests.
  QStringList sections;
  for (const PaletteSectionPlan& section : plan.sections) {
    QStringList buttons;
    for (const PaletteButtonPlan& planned : section.buttons) {
      buttons << (planned.family.isEmpty() ? paletteToolName(planned.id) : planned.family);
    }
    const QString title = section.group == QStringLiteral("MODIFY") ? QStringLiteral("Modify") : QStringLiteral("Create");
    sections << QStringLiteral("%1: %2").arg(title, buttons.join(QStringLiteral(", ")));
  }
  qDebug().noquote() << QStringLiteral("Palette sections: %1").arg(sections.join(QStringLiteral(" | ")));
  if (ids == m_createIds && !m_createButtons.isEmpty()) {
    // The buttons stay; the "…" menus follow the user's layout as it is
    // now (mitcad#5482).
    makeMoreButtons(plan.sections);
    return;
  }
  for (QToolButton* button : std::as_const(m_createButtons)) {
    // A new button may come at the same address: its places are logged
    // afresh.
    m_loggedCorners.remove(button);
    m_loggedPlaces.remove(button);
    delete button; // out of the grid with it
  }
  m_createButtons.clear();
  m_modifyButtons.clear();
  m_families.clear();
  m_createIds = ids;
  for (const PaletteSectionPlan& section : plan.sections) {
    const bool modify = section.group == QStringLiteral("MODIFY");
    QGridLayout* grid = modify ? m_modifyGrid : m_createGrid;
    int index = 0;
    for (const PaletteButtonPlan& planned : section.buttons) {
      QToolButton* button = nullptr;
      if (!planned.family.isEmpty()) {
        button = familyButton(section.group, planned.family, planned.variants, planned.id);
      } else {
        button = commandButton(planned.id, QStringLiteral("paletteCreate_") + planned.id);
        if (button == nullptr) {
          continue;
        }
        // Its click place logged again whenever it moves (mitcad#3785), as
        // a family button's.
        new PlaceWatcher(button, [this] { logCreatePlaces(); });
        // The tool on shows checked (its action's state, MainWindow).
        const QString name = paletteToolName(planned.id);
        connect(button, &QToolButton::toggled, this, [name](bool on) {
          if (on) {
            qDebug().noquote() << QStringLiteral("Palette create checked: %1").arg(name);
          }
        });
      }
      // Seven to a row, as the constraints'.
      grid->addWidget(button, index / kPaletteCreateColumns, index % kPaletteCreateColumns);
      m_createButtons.append(button);
      if (modify) {
        m_modifyButtons.append(button);
      }
      ++index;
    }
  }
  // The "…" buttons after the buttons (mitcad#5482); they show the sections.
  makeMoreButtons(plan.sections);
}

void SketchPalette::makeMoreButtons(const QList<PaletteSectionPlan>& sections) {
  PaletteSectionPlan createPlan;
  PaletteSectionPlan modifyPlan;
  for (const PaletteSectionPlan& section : sections) {
    if (section.group == QStringLiteral("MODIFY")) {
      modifyPlan = section;
    } else if (section.group == QStringLiteral("CREATE")) {
      createPlan = section;
    }
  }
  // The constraints' section: its buttons, each a command of its own.
  PaletteSectionPlan constraintPlan;
  constraintPlan.group = QStringLiteral("CONSTRAINTS");
  for (const QString& id : std::as_const(m_constraintIds)) {
    constraintPlan.buttons.append(PaletteButtonPlan{QString(), id, {}});
  }
  const int modifyCount = static_cast<int>(m_modifyButtons.size());
  const int createCount = static_cast<int>(m_createButtons.size()) - modifyCount;
  makeMoreButton(QStringLiteral("Create"), QStringLiteral("CREATE"), m_createGrid, createPlan, createCount);
  makeMoreButton(QStringLiteral("Modify"), QStringLiteral("MODIFY"), m_modifyGrid, modifyPlan, modifyCount);
  makeMoreButton(QStringLiteral("Constraints"), QStringLiteral("CONSTRAINTS"), m_constraintGrid, constraintPlan,
                 static_cast<int>(m_constraintButtons.size()));
  m_createSection->setVisible(createCount > 0 || m_more.contains(QStringLiteral("Create")));
  m_modifySection->setVisible(modifyCount > 0 || m_more.contains(QStringLiteral("Modify")));
  // "Palette more buttons: Create 15, Modify 21, Constraints 4" (each
  // menu's commands; none: no button), for UI tests.
  QStringList counts;
  for (const QString& title :
       {QStringLiteral("Create"), QStringLiteral("Modify"), QStringLiteral("Constraints")}) {
    counts << QStringLiteral("%1 %2").arg(title).arg(m_more.value(title).ids.size());
  }
  qDebug().noquote() << QStringLiteral("Palette more buttons: %1").arg(counts.join(QStringLiteral(", ")));
}

void SketchPalette::makeMoreButton(const QString& title, const QString& group, QGridLayout* grid,
                                   const PaletteSectionPlan& section, int buttons) {
  if (grid == nullptr) {
    return;
  }
  const auto old = m_more.find(title);
  if (old != m_more.end()) {
    // A new button may come at the same address: its place is logged
    // afresh.
    m_loggedPlaces.remove(old->button);
    delete old->button; // out of the grid with it, its menu too
    qDeleteAll(old->gaps);
    m_more.erase(old);
  }
  // The user's layout's toolbar group, its submenus' commands in one flat
  // list, as its menu shows them (a command that is not there for this run
  // left out, and one the menu has only while something lasts, a drawing
  // sketch's Line Type, mitcad#6869).
  QList<PaletteMoreEntry> entries;
  const CommandLayout& toolbar = CommandLayoutStore::instance().layout();
  if (const LayoutGroup* toolbarGroup = toolbar.group(QStringLiteral("SKETCH"), group)) {
    const QString place = QStringLiteral("SKETCH/") + group;
    QStringList placed;
    appendCommands(toolbarGroup->entries, &placed);
    for (const QString& id : std::as_const(placed)) {
      const QAction* action = m_registry.action(id);
      if (action != nullptr && !commandUnavailable(action) && toolbar.duringAt(place, id).isEmpty()) {
        entries.append(PaletteMoreEntry{id, action->text()});
      }
    }
  }
  const QStringList ids = paletteMoreCommands(entries, section, QLocale(interfaceLanguage()));
  // The empty columns of a short last row keep a button's width, so that
  // the "…" sits at the row's right end, under the rows above.
  int cell = 0;
  for (int i = 0; i < grid->count(); ++i) {
    if (const QWidget* widget = grid->itemAt(i)->widget()) {
      cell = std::max({cell, widget->sizeHint().width(), widget->minimumWidth()});
    }
  }
  if (ids.isEmpty()) {
    for (int column = 0; column < kPaletteCreateColumns; ++column) {
      grid->setColumnMinimumWidth(column, 0);
    }
    return;
  }
  auto* button = new PaletteMoreButton;
  button->setObjectName(QStringLiteral("paletteMore_") + title);
  // The tooltips as words, one per section (translated each).
  QString tip;
  if (title == QStringLiteral("Modify")) {
    tip = tr("More Modify commands");
  } else if (title == QStringLiteral("Constraints")) {
    tip = tr("More constraints");
  } else {
    tip = tr("More Create commands");
  }
  button->setToolTip(tip);
  button->setAccessibleName(tip);
  auto* menu = new QMenu(tip, button);
  menu->setObjectName(QStringLiteral("paletteMoreMenu_") + title);
  menu->setToolTipsVisible(true);
  connect(menu, &QMenu::aboutToShow, menu, [this, title, menu, button] {
    qDebug().noquote() << QStringLiteral("Palette more %1 opened (%2)").arg(title, button->openedBy());
    fillMoreMenu(title, menu);
  });
  connect(menu, &QMenu::aboutToHide, menu,
          [title] { qDebug().noquote() << QStringLiteral("Palette more %1 closed").arg(title); });
  button->setMenu(menu);
  setUpButton(button);
  // Its click place logged again whenever it moves, as the Create buttons'
  // (logCreatePlaces).
  new PlaceWatcher(button, [this] { logCreatePlaces(); });
  const PaletteGridCell at = paletteMoreCell(buttons);
  grid->addWidget(button, at.row, at.column);
  // The empty cells between the row's last button and the "…" filled with
  // an empty widget each (not drawn, no clicks): a grid column with no
  // widget gets no spacing and none of a wider palette's room (Docked), so
  // a short row's "…" would sit left of the last column of the rows above.
  QList<QWidget*> gaps;
  for (int column = buttons % kPaletteCreateColumns; column < at.column; ++column) {
    auto* gap = new QWidget;
    gap->setObjectName(QStringLiteral("paletteMoreGap_") + title);
    gap->setAttribute(Qt::WA_TransparentForMouseEvents);
    gap->setSizePolicy(button->sizePolicy());
    grid->addWidget(gap, at.row, column);
    gap->show();
    gaps.append(gap);
  }
  cell = std::max({cell, button->sizeHint().width(), button->minimumWidth()});
  for (int column = 0; column < kPaletteCreateColumns; ++column) {
    grid->setColumnMinimumWidth(column, cell);
  }
  m_more.insert(title, More{button, ids, gaps});
}

void SketchPalette::fillMoreMenu(const QString& title, QMenu* menu) {
  // The entries made again, so that they are the commands as they are now
  // and in the UI language's order of their names now.
  menu->clear();
  QList<PaletteMoreEntry> entries;
  const QStringList ids = m_more.value(title).ids;
  for (const QString& id : ids) {
    if (const QAction* command = m_registry.action(id)) {
      entries.append(PaletteMoreEntry{id, command->text()});
    }
  }
  QStringList shown;
  QStringList disabled;
  for (const QString& id : paletteMoreCommands(entries, PaletteSectionPlan{}, QLocale(interfaceLanguage()))) {
    const QAction* command = m_registry.action(id);
    if (command == nullptr || !command->isVisible()) {
      continue;
    }
    // An entry of the menu's own with the command's text, icon, state and
    // tooltip (with its shortcut), as a family menu's; its shortcut shown
    // at the right as the toolbar's menus show it, not a second shortcut.
    QString text = command->text();
    if (!command->shortcut().isEmpty()) {
      text += QLatin1Char('\t') + command->shortcut().toString(QKeySequence::NativeText);
    }
    QAction* entry = menu->addAction(command->icon(), text);
    entry->setData(id);
    entry->setToolTip(command->toolTip());
    entry->setEnabled(command->isEnabled());
    entry->setCheckable(command->isCheckable());
    entry->setChecked(command->isChecked());
    connect(entry, &QAction::triggered, this, [this, title, id] {
      QAction* chosen = m_registry.action(id);
      if (chosen == nullptr || !chosen->isEnabled()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Palette more %1 chosen: %2").arg(title, id);
      // As its toolbar entry: the command's own action, counted as any start
      // in a sketch.
      chosen->trigger();
    });
    shown << id;
    if (!command->isEnabled()) {
      disabled << id;
    }
  }
  // "Palette more Create: sketch.add_code, sketch.circular_pattern, …" in
  // the menu's order, and those disabled now, for UI tests.
  qDebug().noquote() << QStringLiteral("Palette more %1: %2").arg(title, shown.join(QStringLiteral(", ")));
  qDebug().noquote() << QStringLiteral("Palette more %1 disabled: %2")
                            .arg(title, disabled.isEmpty() ? QStringLiteral("none")
                                                           : disabled.join(QStringLiteral(", ")));
}

void SketchPalette::logButtons() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // The widget the palette is shown in (a scroll area's viewport): a button
  // beyond its width is clipped.
  const QWidget* view = parentWidget();
  if (view == nullptr) {
    view = this;
  }
  QStringList clipped;
  const auto section = [this, view, &clipped](const QString& title, const QList<QToolButton*>& buttons) {
    QHash<int, int> perRow; // buttons by their top
    for (const QToolButton* button : buttons) {
      // Where to click it, or out of sight when the palette has scrolled
      // it away; kept for logButtonPlace (mitcad#3785).
      const QString place = buttonPlaceLine(button);
      m_loggedPlaces.insert(button, place);
      qDebug().noquote() << place;
      const QPoint corner = button->mapTo(view, QPoint(0, 0));
      // Beyond the view's width, or smaller than its icon (mitcad#1846);
      // a button under a folded heading (mitcad#5526) is not laid out.
      if (button->isVisibleTo(this) &&
          (corner.x() < 0 || corner.x() + button->width() > view->width() ||
           button->width() < button->iconSize().width() || button->height() < button->iconSize().height())) {
        clipped.append(button->objectName());
      }
      const int top = button->mapTo(this, QPoint(0, 0)).y();
      perRow[top] += 1;
    }
    int columns = 0;
    for (const int count : perRow) {
      columns = std::max(columns, count);
    }
    // "Palette Constraints: 13 buttons in 2 rows of 7", for UI tests.
    qDebug().noquote() << QStringLiteral("Palette %1: %2 buttons in %3 rows of %4")
                              .arg(title)
                              .arg(buttons.size())
                              .arg(perRow.size())
                              .arg(columns);
  };
  QList<QToolButton*> create;
  for (QToolButton* button : std::as_const(m_createButtons)) {
    if (!m_modifyButtons.contains(button)) {
      create.append(button);
    }
  }
  section(QStringLiteral("Create"), create);
  section(QStringLiteral("Modify"), m_modifyButtons);
  section(QStringLiteral("Constraints"), m_constraintButtons);
  // The sections' "…" buttons (mitcad#5482), not counted as the sections'
  // buttons: "Palette paletteMore_Create at x,y" (or out of sight), and
  // whether one is clipped.
  for (const QString& title :
       {QStringLiteral("Create"), QStringLiteral("Modify"), QStringLiteral("Constraints")}) {
    const QToolButton* button = m_more.value(title).button;
    if (button == nullptr || button->isHidden()) {
      continue;
    }
    const QString place = buttonPlaceLine(button);
    m_loggedPlaces.insert(button, place);
    qDebug().noquote() << place;
    const QPoint corner = button->mapTo(view, QPoint(0, 0));
    if (corner.x() < 0 || corner.x() + button->width() > view->width() || button->width() < button->sizeHint().width() ||
        button->height() < button->sizeHint().height()) {
      clipped.append(button->objectName());
      // Why (mitcad#5568): "Palette paletteMore_Create clipped: at 236 of
      // 274, 30x25, hint 32x32".
      qDebug().noquote() << QStringLiteral("Palette %1 clipped: at %2 of %3, %4x%5, hint %6x%7")
                                .arg(button->objectName())
                                .arg(corner.x())
                                .arg(view->width())
                                .arg(button->width())
                                .arg(button->height())
                                .arg(button->sizeHint().width())
                                .arg(button->sizeHint().height());
    }
  }
  // The sections' tops in the palette, whether scrolled into sight or not
  // (mitcad#3202): "Palette section places: Create 380, Modify 466,
  // Constraints 520". The variants' options are in Preferences › Sketch
  // since mitcad#5804.
  QStringList places;
  const std::initializer_list<std::pair<QString, const QWidget*>> tops = {
      {QStringLiteral("Create"), m_createSection},
      {QStringLiteral("Modify"), m_modifySection},
      {QStringLiteral("Constraints"), m_constraintSection}};
  for (const auto& [title, widget] : tops) {
    if (widget != nullptr && !widget->isHidden()) {
      places << QStringLiteral("%1 %2").arg(title).arg(widget->mapTo(this, QPoint(0, 0)).y());
    }
  }
  qDebug().noquote() << QStringLiteral("Palette section places: %1").arg(places.join(QStringLiteral(", ")));
  // The family buttons' corners, which open their menus (mitcad#3202):
  // "Palette paletteFamily_Lines corner at x,y".
  for (auto it = m_families.cbegin(); it != m_families.cend(); ++it) {
    const auto* button = static_cast<const PaletteFamilyButton*>(it.value().button);
    if (button->visibleRegion().isEmpty()) {
      continue;
    }
    const QPoint corner = GlassCard::mapToHost(button, button->cornerRect().center());
    const QString line =
        QStringLiteral("Palette %1 corner at %2,%3").arg(button->objectName()).arg(corner.x()).arg(corner.y());
    m_loggedCorners.insert(button, line);
    qDebug().noquote() << line;
  }
  qDebug().noquote() << QStringLiteral("Palette buttons clipped: %1 (palette %2 wide in %3)")
                            .arg(clipped.isEmpty() ? QStringLiteral("none") : clipped.join(QStringLiteral(", ")))
                            .arg(width())
                            .arg(view->width());
}

void SketchPalette::logFamilyCorner(const QToolButton* button) const {
  if (!uiPlacesLogged()) {
    return;
  }
  const auto* family = static_cast<const PaletteFamilyButton*>(button);
  QString line;
  if (family->visibleRegion().isEmpty()) {
    line = QStringLiteral("Palette %1 corner out of sight").arg(family->objectName());
  } else {
    const QPoint corner = GlassCard::mapToHost(family, family->cornerRect().center());
    line = QStringLiteral("Palette %1 corner at %2,%3").arg(family->objectName()).arg(corner.x()).arg(corner.y());
  }
  if (m_loggedCorners.value(button) != line) {
    m_loggedCorners.insert(button, line);
    qDebug().noquote() << line;
  }
}

QString SketchPalette::buttonPlaceLine(const QToolButton* button) const {
  // The middle of the part in sight, or out of sight when the palette has
  // scrolled it away.
  const QRect shown = button->visibleRegion().boundingRect();
  if (shown.isEmpty()) {
    return QStringLiteral("Palette %1 out of sight").arg(button->objectName());
  }
  const QPoint center = GlassCard::mapToHost(button, shown.center());
  return QStringLiteral("Palette %1 at %2,%3").arg(button->objectName()).arg(center.x()).arg(center.y());
}

void SketchPalette::logButtonPlace(const QToolButton* button) const {
  if (!uiPlacesLogged()) {
    return;
  }
  const QString line = buttonPlaceLine(button);
  if (m_loggedPlaces.value(button) != line) {
    m_loggedPlaces.insert(button, line);
    qDebug().noquote() << line;
  }
}

void SketchPalette::logCreatePlaces() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // Every button, not only the one that moved: a place is the middle of the
  // part in sight, and a row that moves off another (the palette's first
  // layout overlapped its rows) changes the other's without moving it.
  for (const QToolButton* button : m_createButtons) {
    if (!button->isVisible()) {
      continue;
    }
    logButtonPlace(button);
  }
  // The "…" buttons' places too (mitcad#5482).
  for (const More& more : m_more) {
    if (more.button != nullptr && more.button->isVisible()) {
      logButtonPlace(more.button);
    }
  }
  for (auto it = m_families.cbegin(); it != m_families.cend(); ++it) {
    if (it.value().button != nullptr && it.value().button->isVisible()) {
      logFamilyCorner(it.value().button);
    }
  }
}

void SketchPalette::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if ((event->type() == QEvent::PaletteChange || event->type() == QEvent::ApplicationPaletteChange) &&
      m_title != nullptr) {
    refreshTitle();
    // Both layouts (mitcad#3709): the accent and the text's tint follow
    // the theme.
    for (QToolButton* button : std::as_const(m_createButtons)) {
      styleButton(button);
    }
    for (QToolButton* button : std::as_const(m_constraintButtons)) {
      styleButton(button);
    }
    for (const More& more : std::as_const(m_more)) {
      styleButton(more.button);
    }
    for (QToolButton* button : {m_symbolFilter, m_symbolFilterClear}) {
      styleButton(button);
    }
  }
}

void SketchPalette::refreshTitle() {
  // In the palette's section headings' colour, which can be read on the
  // see-through card over any view background (mitcad#6416).
  const QColor quiet = themeColor(quietTextRole(), palette());
  const FeatureName name = m_naming.name && m_c.isActive() ? m_naming.name() : FeatureName();
  m_title->setText(name.shown ? tr("<b>Sketch Palette</b>")
                              : tr("<b>Sketch Palette</b> <span style='color:%2'>%1</span>")
                                    .arg(m_c.model().name.toHtmlEscaped(), quiet.name()));
  showName(name);
  // What the sketch lies on (mitcad#4296), in the title's subdued colour;
  // a plane or face that is gone in the warning colour.
  const SketchPlaneText plane = m_planeText && m_c.isActive() ? m_planeText(m_c.uid()) : SketchPlaneText();
  QPalette planeColors = m_plane->palette();
  planeColors.setColor(QPalette::WindowText, plane.lost ? warningColor(palette()) : quiet);
  m_plane->setPalette(planeColors);
  static_cast<PlaneLine*>(m_plane)->setFullText(plane.text);
  m_plane->setVisible(!plane.text.isEmpty());
  const QString line = plane.text.isEmpty() ? QString() : QStringLiteral("%1: %2").arg(m_c.model().name, plane.text);
  if (line != m_loggedPlane) {
    m_loggedPlane = line;
    if (!line.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Palette sketch plane: %1").arg(line);
    }
  }
}

void SketchPalette::refreshName() {
  if (m_naming.name && m_c.isActive()) {
    showName(m_naming.name());
  }
}

void SketchPalette::showName(const FeatureName& name) {
  m_nameField->showName(name);
  m_namePlace->place();
  if (const QString shown = name.shown ? name.name : QString(); shown != m_loggedName) {
    m_loggedName = shown;
    if (!shown.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Palette sketch name: %1").arg(shown);
    }
  }
}

void SketchPalette::refresh() {
  // A part of "sketch reload changed" (mitcad#4966), with MITCAD_LOG_TIMING.
  ScopedTiming timing("sketch palette refresh");
  const SketchModel& model = m_c.model();
  refreshTitle();
  QString status;
  // The solve's states at their levels (mitcad#1040): conflicting
  // constraints and a solve that did not converge are errors, with the
  // error's icon.
  // Conflicting constraints are a link that selects them (mitcad#1566); the
  // view paints them meanwhile.
  const bool conflicting = !model.conflicts.empty();
  m_status->setToolTip(conflicting ? tr("Click to select the constraints and dimensions that conflict") : QString());
  if (!conflicting) {
    m_conflictLinkShown = false;
  }
  if (conflicting) {
    status = QStringLiteral("%1&nbsp;<a href='conflicts' style='color:%2; text-decoration: underline;'>%3</a>")
                 .arg(noticeIconHtml(NoticeLevel::Error), errorColor(palette()).name(), tr("Conflicting constraints"));
    if (!m_conflictLinkShown) {
      // Once laid out: where it is, for UI tests.
      TestSync::singleShot(50, this, [this] { logConflictLink(); });
    }
  } else if (!model.error.isEmpty()) {
    status = QStringLiteral("%1&nbsp;<span style='color:%2'>%3</span>")
                 .arg(noticeIconHtml(NoticeLevel::Error), errorColor(palette()).name(),
                      tr("Did not solve: %1").arg(mitcad::modelMessage(model.error)).toHtmlEscaped());
  } else if (model.fullyConstrained()) {
    status = tr("Fully constrained");
  } else {
    status = tr("%n degree(s) of freedom", nullptr, model.dof);
  }
  m_statusHtml = status;
  // The degrees of freedom and Fully constrained are the view's badge's
  // ("Sketch1: 3 degrees of freedom", SketchOverlay::badgeLayout), always
  // shown while the sketch is edited: not a second text for them here
  // (mitcad#5568). The conflicts' link and a solve that failed, with its
  // reason, stay: what they say and do the badge does not. statusText()
  // still reads every state. The label stays in the layout, empty (the
  // palette keeps its height at its size hint itself: minimumSizeHint).
  m_status->setText(conflicting || !model.error.isEmpty() ? status : QString());
  placePair(); // beside a status or in its empty place (mitcad#8214)
  // What the label shows, for UI tests (mitcad#5724: none while the badge
  // says the degrees of freedom).
  const QString statusLine = m_status->text().isEmpty() ? QStringLiteral("none") : m_status->text();
  if (statusLine != m_loggedStatus) {
    m_loggedStatus = statusLine;
    qDebug().noquote() << QStringLiteral("Sketch Palette status: %1").arg(logname::text(statusLine));
  }
  // Redundant constraints a warning, unmet inactive ones information, as
  // the model's notices say (mitcad#1040).
  // Their messages in the interface language (mitcad#5922); the log keeps
  // the model's English, as the UI tests read it.
  QStringList solve;
  QStringList solveLog;
  const ShownText shown = [](const QString& english) { return mitcad::modelMessage(english); };
  for (const PaletteNotice& notice : paletteNotices(model.notices, model.warnings, shown)) {
    if (notice.target.isEmpty()) {
      solve << noticeHtml(notice.level, notice.shown, palette());
    } else {
      // About one constraint (mitcad#1992): a link to it.
      solve << QStringLiteral("%1&nbsp;<a href='%2' style='color:%3; text-decoration: underline;'>%4</a>")
                   .arg(noticeIconHtml(notice.level), notice.target.toHtmlEscaped(),
                        noticeColor(notice.level, palette()).name(),
                        noticeLevelText(notice.level, notice.shown).toHtmlEscaped());
    }
    solveLog << QStringLiteral("%1: %2").arg(noticeLevelName(notice.level), notice.english);
  }
  m_solve->setText(solve.join(QStringLiteral("<br>")));
  m_solve->setVisible(!solve.isEmpty());
  const QString solveLine = solveLog.join(QStringLiteral("; "));
  if (solveLine != m_loggedSolve) {
    m_loggedSolve = solveLine;
    qDebug().noquote() << QStringLiteral("Sketch Palette solve: %1")
                              .arg(solveLine.isEmpty() ? QStringLiteral("none") : solveLine);
  }
  // What the evaluation warns about (mitcad#232: projections that could
  // not follow their sources), as links to what they are about (mitcad#264);
  // also the solve's redundant constraints, grouped by the offset, pattern
  // or sketch they come from, as links to what they name (mitcad#1171).
  // The first of them the sketch feature's own, acknowledged together from
  // here as from the Timeline (mitcad#3956).
  m_warnings->setWarnings(model.warnings, model.warningEntities, model.featureWarnings, model.warningsAcknowledged);
  // "Sketch Palette acknowledgement: 2 feature warnings, acknowledged" (or
  // "active", or "none"), when it changes, for UI tests.
  const QString acknowledgementLine =
      model.featureWarnings == 0
          ? QStringLiteral("none")
          : QStringLiteral("%1 feature warning%2, %3")
                .arg(model.featureWarnings)
                .arg(model.featureWarnings == 1 ? QString() : QStringLiteral("s"),
                     model.warningsAcknowledged ? QStringLiteral("acknowledged") : QStringLiteral("active"));
  if (acknowledgementLine != m_loggedAcknowledgement) {
    m_loggedAcknowledgement = acknowledgementLine;
    qDebug().noquote() << QStringLiteral("Sketch Palette acknowledgement: %1").arg(acknowledgementLine);
  }
  // "Sketch Palette warnings: An offset: 2 dimensions follow from the
  // others" and the redundant constraints' ids ("Sketch Palette redundant:
  // k7, k9"), when they change, for UI tests and the log.
  const QString warningsLine =
      model.warnings.isEmpty() ? QStringLiteral("none") : model.warnings.join(QStringLiteral("; "));
  if (warningsLine != m_loggedWarnings) {
    m_loggedWarnings = warningsLine;
    qDebug().noquote() << QStringLiteral("Sketch Palette warnings: %1").arg(logname::text(warningsLine));
  }
  const QString redundantLine =
      model.redundant.isEmpty() ? QStringLiteral("none") : model.redundant.join(QStringLiteral(", "));
  if (redundantLine != m_loggedRedundant) {
    m_loggedRedundant = redundantLine;
    qDebug().noquote() << QStringLiteral("Sketch Palette redundant: %1").arg(redundantLine);
  }
  // The clean-up offered while projections cannot follow (mitcad#252).
  // Project Again beside it, for those whose sources are there (mitcad#1303).
  if (model.staleProjections != m_cleanUpOffered || model.projectAgain != m_projectAgainOffered) {
    m_cleanUpOffered = model.staleProjections;
    m_projectAgainOffered = model.projectAgain;
    m_cleanUp->setVisible(m_cleanUpOffered);
    m_projectAgain->setVisible(m_projectAgainOffered);
    if (m_cleanUpOffered) {
      // Once it is laid out.
      TestSync::singleShot(50, this, [this] { logCleanUp(); });
    }
  }
  // Edit Convert to Curve and Convert to Unlinked Sketch Geometry while a
  // linked Convert to Curve is out of date (mitcad#4153).
  const sketch::CurveFitData* stale = model.outOfDateFit();
  const QString fitOffered = stale != nullptr ? stale->id : QString();
  if (fitOffered != m_fitOffered) {
    m_fitOffered = fitOffered;
    m_editFit->setVisible(!fitOffered.isEmpty());
    m_unlinkFit->setVisible(!fitOffered.isEmpty());
    // "Sketch Palette out of date: k8" (or "none"), for UI tests.
    qDebug().noquote() << QStringLiteral("Sketch Palette out of date: %1")
                              .arg(fitOffered.isEmpty() ? QStringLiteral("none") : fitOffered);
    if (!fitOffered.isEmpty()) {
      TestSync::singleShot(50, this, [this] { logCleanUp(); });
    }
  }
  const auto set = [](QCheckBox* box, bool on) {
    const QSignalBlocker block(box);
    box->setChecked(on);
  };
  refreshConstruction();
  set(m_grid, m_c.gridSnap());
  set(m_extensions, m_c.extensionSnap());
  set(m_alignment, m_c.pointAlignment());
  set(m_dimensions, m_c.showDimensions());
  set(m_constraints, m_c.showConstraints());
  refreshSymbolFilter(); // on or off (mitcad#3239)
  set(m_points, m_c.showPoints());
  set(m_axes, m_c.showAxes());
  set(m_profiles, m_c.showProfiles());
  // Show Open Ends and the count of the model's last answer (mitcad#5753):
  // after each edit, Undo and Redo, as the view's marks. The choice stays
  // when the edit ends (mitcad#6296), the count goes with the sketch.
  set(m_openEnds, m_c.showOpenEnds());
  {
    const QString count =
        tr("Open ends: %1").arg(static_cast<qulonglong>(model.openEnds.size()));
    m_openEndsCount->setText(count);
    const bool counted = m_c.isActive() && m_c.showOpenEnds();
    m_openEndsCount->setVisible(counted);
    // "Sketch Palette open ends: Open ends: 6" (or "hidden"), for UI tests.
    const QString openEndsText = counted ? count : QStringLiteral("hidden");
    if (openEndsText != m_loggedOpenEnds) {
      m_loggedOpenEnds = openEndsText;
      qDebug().noquote() << QStringLiteral("Sketch Palette open ends: %1").arg(openEndsText);
    }
  }
  set(m_unconstrained, m_c.showUnconstrained());
  // Checked = shown (mitcad#5804).
  set(m_showAbove, !m_c.hideAbove());
  // Follows the key and the sketch's menu at once (mitcad#3236): checked
  // unless the bodies are hidden, faded ones counting as shown; logged
  // as the sketch opens and when it changes, for UI tests ("Palette Bodies
  // shown" or "… hidden").
  set(m_showBodies, !m_c.bodiesHidden());
  const int bodiesShown = m_c.bodiesHidden() ? 0 : 1;
  if (bodiesShown != m_loggedBodiesShown) {
    m_loggedBodiesShown = bodiesShown;
    qDebug().noquote() << QStringLiteral("Palette Bodies %1")
                              .arg(bodiesShown != 0 ? QStringLiteral("shown") : QStringLiteral("hidden"));
  }
  refreshSpatial();
  refreshFlip();
  // Undo may have taken the tool's entities back.
  refreshAuto();
}

void SketchPalette::showPair(const QString& row, bool waiting) {
  if (row != m_pair->text()) {
    m_pair->setText(row);
    placePair();
  }
  if (waiting) {
    return; // the row's room alone: logged once the answer is there
  }
  const QString line = row.isEmpty() ? QStringLiteral("none") : QTextDocumentFragment::fromHtml(row).toPlainText();
  if (line != m_loggedPair) {
    m_loggedPair = line;
    qDebug().noquote() << QStringLiteral("Sketch Palette pair: %1").arg(line);
  }
}

void SketchPalette::placePair() {
  const bool shown = !m_pair->text().isEmpty();
  // The status first: both at once would make the palette a line higher.
  m_status->setVisible(!shown || !m_status->text().isEmpty());
  m_pair->setVisible(shown);
}

void SketchPalette::refreshConstruction() {
  using Selected = SketchController::SelectedConstruction;
  const Selected selected = m_c.selectedConstruction();
  Qt::CheckState state = Qt::Unchecked;
  QString line;
  switch (selected) {
  case Selected::NoCurves:
    state = m_c.construction() ? Qt::Checked : Qt::Unchecked;
    line = QStringLiteral("new geometry %1").arg(m_c.construction() ? QStringLiteral("on") : QStringLiteral("off"));
    break;
  case Selected::None:
    line = QStringLiteral("selection off");
    break;
  case Selected::All:
    state = Qt::Checked;
    line = QStringLiteral("selection on");
    break;
  case Selected::Mixed:
    state = Qt::PartiallyChecked;
    line = QStringLiteral("selection mixed");
    break;
  }
  {
    const QSignalBlocker block(m_construction);
    // Partly checked only to show a mixed selection: a click goes on to
    // checked and the next refresh takes the third state away again.
    m_construction->setTristate(state == Qt::PartiallyChecked);
    m_construction->setCheckState(state);
  }
  if (line != m_loggedConstruction) {
    m_loggedConstruction = line;
    // "Sketch Palette construction: selection mixed", for UI tests.
    qDebug().noquote() << QStringLiteral("Sketch Palette construction: %1").arg(line);
  }
}

void SketchPalette::refreshSpatial() {
  // Not while a tool has pending input: it is finished or Escaped first
  // (mitcad#1544).
  const bool pending = m_c.tool() != nullptr || m_c.valueEditorOpen();
  const QString tip = pending ? tr("Finish or Escape the active tool first, then turn the sketch into a 3D sketch")
                              : tr("Turns this sketch into a 3D sketch in place, keeping all its geometry");
  {
    const QSignalBlocker block(m_spatial);
    m_spatial->setChecked(false);
  }
  if (m_spatial->isEnabled() == pending || m_spatial->toolTip() != tip) {
    m_spatial->setEnabled(!pending);
    m_spatial->setToolTip(tip);
    qDebug().noquote() << QStringLiteral("Palette 3D Sketch %1")
                              .arg(pending ? QStringLiteral("disabled: a tool has pending input")
                                           : QStringLiteral("enabled"));
  }
}

void SketchPalette::refreshFlip() {
  m_flip->setVisible(!m_c.isDrawingSketch());
  // The face gives such a sketch its side: Redefine Sketch Plane has no
  // Flip there either (mitcad#1768).
  const bool curved = m_c.model().surface.has_value();
  m_flip->setEnabled(!curved);
  m_flip->setToolTip(curved ? tr("A sketch on a curved face cannot be turned over: the face gives its side")
                            : QObject::tr("Turns the sketch over: its normal reversed"));
}

void SketchPalette::refreshAuto() {
  const AutoConstraintSession& session = m_c.autoConstraints();
  const bool shown = m_c.autoConstraintsShown();
  {
    const QSignalBlocker blockFirst(m_autoFirst);
    const QSignalBlocker blockLast(m_autoLast);
    (session.link() == AutoConstraintSession::Link::First ? m_autoFirst : m_autoLast)->setChecked(true);
  }
  const QStringList offered = session.types();
  QStringList states;
  for (const QString& type : autoConstraintTypes()) {
    QCheckBox* box = m_autoChecks.value(type);
    const QSignalBlocker block(box);
    box->setVisible(offered.contains(type));
    box->setChecked(session.checked(type));
    if (offered.contains(type)) {
      states << QStringLiteral("%1 (%2)").arg(box->text(), box->isChecked() ? QStringLiteral("x") : QStringLiteral(" "));
    }
  }
  m_autoSection->setVisible(shown);
  if (!shown) {
    m_c.setAutoHover(false);
  }
  const auto mark = [](const QRadioButton* button) {
    return QStringLiteral("%1 (%2)").arg(button->text(), button->isChecked() ? QStringLiteral("x") : QStringLiteral(" "));
  };
  const QString summary = shown ? QStringLiteral("%1, %2; %3")
                                      .arg(mark(m_autoFirst), mark(m_autoLast), states.join(QStringLiteral(", ")))
                                : QStringLiteral("hidden");
  if (summary == m_autoLogged) {
    return;
  }
  m_autoLogged = summary;
  // "Palette Auto constraint: Link to first ( ), Link to last (x); Equal ( ), …", for UI tests.
  qDebug().noquote() << QStringLiteral("Palette %1: %2").arg(m_autoSection->accessibleName(), summary);
  if (shown) {
    // Once the section is laid out.
    TestSync::singleShot(50, this, [this] {
      emit autoSectionShown(m_autoSection);
      logAutoLayout();
    });
  }
}

void SketchPalette::logPlaces() {
  logLayout();
  logAutoLayout();
}

void SketchPalette::logAutoLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!m_autoSection->isVisible()) {
    return;
  }
  const QPoint section = GlassCard::mapToHost(m_autoSection, m_autoSection->rect().center());
  qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(m_autoSection->objectName()).arg(section.x()).arg(section.y());
  for (const QRadioButton* button : {m_autoFirst, m_autoLast}) {
    const QPoint center = indicatorCenter(button, QStyle::SE_RadioButtonIndicator);
    qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(button->objectName()).arg(center.x()).arg(center.y());
  }
  for (const QString& type : autoConstraintTypes()) {
    const QCheckBox* box = m_autoChecks.value(type);
    if (box->isVisible()) {
      const QPoint center = indicatorCenter(box, QStyle::SE_CheckBoxIndicator);
      qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(box->objectName()).arg(center.x()).arg(center.y());
    }
  }
}

bool SketchPalette::event(QEvent* event) {
  switch (event->type()) {
  case QEvent::ParentChange:
    // The view the palette is shown in (a scroll area's viewport): its
    // width decides Keep Selection's row (mitcad#5804).
    if (m_watchedView != nullptr) {
      m_watchedView->removeEventFilter(this);
    }
    m_watchedView = parentWidget();
    if (m_watchedView != nullptr) {
      m_watchedView->installEventFilter(this);
    }
    break;
  case QEvent::Show:
  case QEvent::LayoutRequest:
    TestSync::singleShot(0, this, [this] { fitSettingsRow(); });
    checkRowPlaces();
    break;
  case QEvent::Resize:
    checkRowPlaces();
    break;
  case QEvent::Hide:
    m_loggedRows.clear();
    break;
  default:
    break;
  }
  return QWidget::event(event);
}

QList<QCheckBox*> SketchPalette::optionBoxes() const {
  return {m_construction, m_keepSelection, m_bodyConstruction, m_spatial, m_dimensions, m_axes, m_constraints, m_points,
          m_profiles, m_openEnds, m_unconstrained, m_showBodies, m_showAbove, m_grid, m_extensions, m_alignment};
}

QList<QPoint> SketchPalette::rowPlaces() const {
  QList<QPoint> places;
  for (const QCheckBox* box : optionBoxes()) {
    places.append(box->isVisibleTo(this) ? box->mapTo(this, QPoint(0, 0)) : QPoint(-1, -1));
  }
  return places;
}

void SketchPalette::checkRowPlaces() {
  if (m_loggedRows.isEmpty() || m_checkingRows) {
    return;
  }
  m_checkingRows = true;
  // Once the layout under way is done.
  TestSync::singleShot(0, this, [this] {
    m_checkingRows = false;
    if (isVisible() && !m_loggedRows.isEmpty() && rowPlaces() != m_loggedRows) {
      logPlaces();
    }
  });
}

void SketchPalette::fitSettingsRow() {
  const QWidget* view = parentWidget();
  if (view == nullptr || m_settingsRows == nullptr || m_constructionRow == nullptr || !isVisible()) {
    return;
  }
  const int width = view->width();
  // A view not laid out yet, narrower than the tool sections (which never
  // get narrower), decides nothing.
  int tools = 0;
  for (const QWidget* section : {m_createSection, m_modifySection, m_constraintSection}) {
    if (section != nullptr && section->isVisible()) {
      tools = std::max(tools, section->minimumSizeHint().width());
    }
  }
  const bool joined = m_constructionRow->indexOf(m_keepSelection) >= 0;
  if (joined) {
    const int need = minimumSizeHint().width();
    if (width >= need || width < tools) {
      return;
    }
    m_joinedWidth = need;
    m_constructionRow->removeWidget(m_keepSelection);
    m_settingsRows->insertWidget(m_settingsRows->indexOf(m_constructionRow) + 1, m_keepSelection);
  } else {
    if (width < m_joinedWidth) {
      return;
    }
    m_settingsRows->removeWidget(m_keepSelection);
    m_constructionRow->insertWidget(1, m_keepSelection);
  }
  // "Palette Keep selection on a row of its own (view 274 px, 318 px with
  // it on Construction (X)'s row)", or "… on Construction (X)'s row (…)".
  qDebug().noquote() << QStringLiteral("Palette Keep selection %1 (view %2 px, %3 px with it on Construction (X)'s row)")
                            .arg(joined ? QStringLiteral("on a row of its own")
                                        : QStringLiteral("on Construction (X)'s row"))
                            .arg(width)
                            .arg(m_joinedWidth);
}

bool SketchPalette::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_watchedView.data() && event->type() == QEvent::Resize) {
    TestSync::singleShot(0, this, [this] { fitSettingsRow(); });
  }
  if (watched == m_autoSection) {
    if (event->type() == QEvent::Enter) {
      m_c.setAutoHover(true);
    } else if (event->type() == QEvent::Leave || event->type() == QEvent::Hide) {
      m_c.setAutoHover(false);
    }
  }
  return QWidget::eventFilter(watched, event);
}

void SketchPalette::logLayout() const {
  if (!uiPlacesLogged()) {
    return;
  }
  m_loggedRows = rowPlaces();
  for (const QCheckBox* box : optionBoxes()) {
    // The box's indicator: a click there toggles it whatever the width of
    // the label, which a click on the widget's middle may miss.
    QStyleOptionButton option;
    option.initFrom(box);
    option.text = box->text();
    const QRect indicator = box->style()->subElementRect(QStyle::SE_CheckBoxIndicator, &option, box);
    // Under a folded heading (mitcad#5526: Settings, Show, Snap to): not a
    // place to click.
    if (!box->isVisibleTo(this)) {
      qDebug().noquote() << QStringLiteral("Palette %1 out of sight").arg(box->objectName());
      continue;
    }
    const QPoint center = GlassCard::mapToHost(box, indicator.center());
    qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(box->objectName()).arg(center.x()).arg(center.y());
  }
  // The sketch's name field (mitcad#6699) and the settings button at the
  // title row's right end (mitcad#5804), for UI tests that click them.
  if (m_nameField != nullptr && m_nameField->isVisible()) {
    const QPoint center = GlassCard::mapToHost(m_nameField, m_nameField->rect().center());
    qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3")
                              .arg(m_nameField->objectName())
                              .arg(center.x())
                              .arg(center.y());
  }
  if (m_settingsButton != nullptr && m_settingsButton->isVisible()) {
    const QPoint center = GlassCard::mapToHost(m_settingsButton, m_settingsButton->rect().center());
    qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3")
                              .arg(m_settingsButton->objectName())
                              .arg(center.x())
                              .arg(center.y());
  }
  logHeadings();
  // The symbol filter and, while it is on, Remove Filter (mitcad#3239).
  for (const QToolButton* button : {m_symbolFilter, m_symbolFilterClear}) {
    if (button != nullptr && button->isVisible()) {
      const QPoint center = GlassCard::mapToHost(button, button->rect().center());
      qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(button->objectName()).arg(center.x()).arg(center.y());
    }
  }
  if (const QWidget* finish = m_finish) {
    const QPoint center = GlassCard::mapToHost(finish, finish->rect().center());
    qDebug().noquote() << QStringLiteral("Palette Finish Sketch at %1,%2").arg(center.x()).arg(center.y());
  }
  if (const QWidget* cancel = m_cancel) {
    // Cancel Sketch beside it, for UI tests that click it (mitcad#2225).
    const QPoint center = GlassCard::mapToHost(cancel, cancel->rect().center());
    qDebug().noquote() << QStringLiteral("Palette Cancel Sketch at %1,%2").arg(center.x()).arg(center.y());
  }
  // Look At, for UI tests that click it (mitcad#1060): where it shows, or
  // out of sight while the palette has scrolled it away (a Command card
  // below a nested orientation cube, mitcad#2872, is too short for it).
  // Flip Sketch beside it the same way (mitcad#6971).
  const auto logButton = [](const QAbstractButton* button, const QString& name) {
    if (button == nullptr || !button->isVisible()) {
      return;
    }
    const QRect shown = button->visibleRegion().boundingRect();
    if (shown.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Palette %1 out of sight").arg(name);
    } else {
      const QPoint center = GlassCard::mapToHost(button, shown.center());
      qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(name).arg(center.x()).arg(center.y());
    }
  };
  logButton(m_lookAt, QStringLiteral("Look At"));
  logButton(m_flip, QStringLiteral("Flip Sketch"));
  // Each option row's place and size against its size hint, and the
  // palette's against its own: a row laid out below its hint overlaps the
  // next one (mitcad#470). A row shared by two boxes is logged once, by
  // its first box (Line Extensions shares Grid's, Axes Dimensions',
  // Profiles Points', Bodies Unconstrained's); Cancel Sketch shares Finish
  // Sketch's row (mitcad#2225).
  for (const QWidget* row : std::initializer_list<const QWidget*>{
           m_construction, m_spatial, m_dimensions, m_constraints, m_points, m_openEnds, m_unconstrained,
           m_showAbove, m_grid, m_alignment, m_finish}) {
    if (row == nullptr) {
      continue;
    }
    const QPoint corner = GlassCard::mapToHost(row, QPoint(0, 0));
    qDebug().noquote() << QStringLiteral("Palette row %1 at %2,%3 size %4x%5, hint %6x%7")
                              .arg(row->objectName())
                              .arg(corner.x())
                              .arg(corner.y())
                              .arg(row->width())
                              .arg(row->height())
                              .arg(row->sizeHint().width())
                              .arg(row->sizeHint().height());
  }
  // Project Body References as Construction's row against what it holds, its
  // box and its text at the width the text has: no empty line under it.
  if (const QWidget* row = m_bodyConstruction->parentWidget();
      row != nullptr && row->layout() != nullptr && m_bodyConstruction->isVisible()) {
    qDebug().noquote() << QStringLiteral("Palette body references row %1 px high, its box %2 px, its text %3 px")
                              .arg(row->height())
                              .arg(row->layout()->itemAt(0)->sizeHint().height())
                              .arg(m_bodyConstructionText->heightForWidth(m_bodyConstructionText->width()));
  }
  logView();
  qDebug().noquote() << QStringLiteral("Palette size %1x%2, hint %3x%4, minimum hint %5x%6")
                            .arg(width())
                            .arg(height())
                            .arg(sizeHint().width())
                            .arg(sizeHint().height())
                            .arg(minimumSizeHint().width())
                            .arg(minimumSizeHint().height());
  // Whether its column has a height for its width (the scroll area lays it
  // out at least that high, else at its minimum hint), and the column's
  // items laid out lower than they ask for (mitcad#5568: the Docked
  // palette's "…" buttons clipped): "Palette height for width 833;
  // squeezed: none".
  if (QLayout* column = layout(); column != nullptr) {
    QStringList squeezed;
    for (int i = 0; i < column->count(); ++i) {
      QLayoutItem* item = column->itemAt(i);
      if (item == nullptr || item->isEmpty()) {
        continue;
      }
      const QRect box = item->geometry();
      const QSize hint = item->sizeHint();
      if (box.height() < hint.height()) {
        QString name = QStringLiteral("item %1").arg(i);
        if (const QWidget* widget = item->widget(); widget != nullptr && !widget->objectName().isEmpty()) {
          name = widget->objectName();
        } else if (const QLayout* inner = item->layout(); inner != nullptr) {
          for (int j = 0; j < inner->count(); ++j) {
            if (const QWidget* rowWidget = inner->itemAt(j)->widget(); rowWidget != nullptr) {
              name = QStringLiteral("row of %1").arg(rowWidget->objectName());
              break;
            }
          }
        }
        squeezed << QStringLiteral("%1 %2 high, hint %3").arg(name).arg(box.height()).arg(hint.height());
      }
    }
    qDebug().noquote() << QStringLiteral("Palette height for width %1; squeezed: %2")
                              .arg(column->hasHeightForWidth() ? column->totalHeightForWidth(width()) : -1)
                              .arg(squeezed.isEmpty() ? QStringLiteral("none") : squeezed.join(QStringLiteral(", ")));
  }
  logButtons();
  logRows();
  m_warnings->logLayout();
  logCleanUp();
}

void SketchPalette::logHeadings() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // The Floating layout's folding headings (mitcad#5526), for UI tests that
  // click them: "Palette heading Settings at x,y (shown)", or "(folded)";
  // out of sight when the palette has scrolled one away. A section not
  // shown now (Auto constraint without a drawing tool) is left out.
  for (const QToolButton* heading : m_sectionHeadings) {
    if (!heading->isVisibleTo(this)) {
      continue;
    }
    const QRect shown = heading->visibleRegion().boundingRect();
    if (shown.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Palette heading %1 out of sight").arg(heading->text());
      continue;
    }
    const QPoint center = GlassCard::mapToHost(heading, shown.center());
    qDebug().noquote() << QStringLiteral("Palette heading %1 at %2,%3 (%4)")
                              .arg(heading->text())
                              .arg(center.x())
                              .arg(center.y())
                              .arg(heading->isChecked() ? QStringLiteral("shown") : QStringLiteral("folded"));
  }
}

void SketchPalette::logView() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // The view the rows show in (the scroll area's viewport): Finish Sketch,
  // taken out of the palette below it, is checked against the view rather
  // than against rows scrolled out of sight under it (mitcad#3022).
  if (const QWidget* view = parentWidget(); view != nullptr) {
    const QPoint corner = GlassCard::mapToHost(view, QPoint(0, 0));
    qDebug().noquote() << QStringLiteral("Palette view at %1,%2 size %3x%4")
                              .arg(corner.x())
                              .arg(corner.y())
                              .arg(view->width())
                              .arg(view->height());
  }
}

void SketchPalette::logRows() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // The widget the palette is shown in (a scroll area's viewport).
  const QWidget* view = parentWidget();
  if (view == nullptr) {
    view = this;
  }
  QStringList cut;
  int count = 0;
  // A row is whole when it lies within its place (`host`) and is at least as
  // wide as it asks for: a label or a box narrower than its size hint is cut
  // at the right, one left of the place's edge at the left (the palette
  // scrolled sideways). A word-wrapped label only has to lie within it; a
  // section at least its minimum size hint.
  const auto check = [&cut, &count](const QWidget* row, const QWidget* host) {
    if (row == nullptr || !row->isVisible()) {
      return;
    }
    ++count;
    const int left = row->mapTo(host, QPoint(0, 0)).x();
    const int right = left + row->width();
    int needs = 0;
    const auto* label = qobject_cast<const QLabel*>(row);
    if (label != nullptr) {
      needs = label->wordWrap() ? 0 : label->sizeHint().width();
    } else if (qobject_cast<const QAbstractButton*>(row) != nullptr || qobject_cast<const QComboBox*>(row) != nullptr) {
      needs = row->sizeHint().width();
    } else {
      needs = row->minimumSizeHint().width(); // a section, the warnings
    }
    if (left < 0 || right > host->width() || row->width() < needs) {
      const QString name = row->objectName().isEmpty() ? QString::fromLatin1(row->metaObject()->className())
                                                       : row->objectName();
      cut << QStringLiteral("%1 %2..%3 of %4 (needs %5)").arg(name).arg(left).arg(right).arg(host->width()).arg(needs);
    }
  };
  if (QLayout* column = layout()) {
    for (int i = 0; i < column->count(); ++i) {
      check(column->itemAt(i)->widget(), view);
    }
  }
  for (const QWidget* row : std::initializer_list<const QWidget*>{
           m_construction, m_keepSelection, m_bodyConstruction, m_bodyConstructionText, m_spatial, m_dimensions, m_axes,
           m_constraints, m_points, m_profiles, m_openEnds, m_openEndsCount, m_unconstrained, m_showBodies, m_showAbove,
           m_grid, m_extensions, m_alignment, m_lookAt, m_flip, m_projectAgain, m_cleanUp, m_autoFirst, m_autoLast,
           m_status, m_symbolFilter, m_symbolFilterClear, m_title, m_nameField, m_plane, m_settingsButton}) {
    check(row, view);
  }
  for (const QCheckBox* box : std::as_const(m_autoChecks)) {
    check(box, view);
  }
  // Finish Sketch and Cancel Sketch under the scroll area (wrapPalette),
  // within the page.
  if (m_finishButtons != nullptr && m_finishButtons->parentWidget() != nullptr &&
      m_finishButtons->parentWidget() != this) {
    check(m_finish, m_finishButtons->parentWidget());
    check(m_cancel, m_finishButtons->parentWidget());
  }
  // "Palette rows cut: none (24 rows within 586 px)", for UI tests
  // (mitcad#1825).
  qDebug().noquote() << QStringLiteral("Palette rows cut: %1 (%2 rows within %3 px)")
                            .arg(cut.isEmpty() ? QStringLiteral("none") : cut.join(QStringLiteral(", ")))
                            .arg(count)
                            .arg(view->width());
}

void SketchPalette::selectWarning(int index) {
  const SketchModel& model = m_c.model();
  if (index < 0 || static_cast<std::size_t>(index) >= model.warningEntities.size()) {
    return;
  }
  const QStringList& entities = model.warningEntities[static_cast<std::size_t>(index)];
  // "Palette: warning 0 selects 8 entities: p1, p2, c3, ...", for UI tests.
  qDebug().noquote() << QStringLiteral("Palette: warning %1 selects %2 entities: %3")
                            .arg(index)
                            .arg(entities.size())
                            .arg(entities.join(QStringLiteral(", ")));
  m_c.selectEntities(entities, true);
}

void SketchPalette::selectConflicts() {
  // "Palette: conflicting constraints select 2 items: k5, k9", for UI
  // tests (mitcad#1566).
  const QStringList items = m_c.conflicts();
  const int selected = m_c.selectConflicts();
  qDebug().noquote() << QStringLiteral("Palette: conflicting constraints select %1 items: %2")
                            .arg(selected)
                            .arg(items.join(QStringLiteral(", ")));
}

void SketchPalette::logConflictLink() {
  m_conflictLinkShown = !m_c.model().conflicts.empty() && m_status->isVisible();
  if (!m_conflictLinkShown || !uiPlacesLogged()) {
    return;
  }
  // "Palette conflict link at x,y", for UI tests.
  const QPoint center = GlassCard::mapToHost(m_status, m_status->rect().center());
  qDebug().noquote() << QStringLiteral("Palette conflict link at %1,%2").arg(center.x()).arg(center.y());
}

void SketchPalette::repairFit(const QString& command) {
  const sketch::CurveFitData* stale = m_c.model().outOfDateFit();
  if (stale == nullptr) {
    return;
  }
  // "Palette: Edit Convert to Curve of k8 from the warning", for UI tests.
  qDebug().noquote() << QStringLiteral("Palette: %1 of %2 from the warning").arg(command, stale->id);
  const QStringList splines = stale->splines;
  // The first spline alone opens Edit Convert to Curve with its record;
  // Convert to Unlinked Sketch Geometry takes the whole record anyway.
  m_c.selectEntities(command == QStringLiteral("sketch.edit_convert_to_curve") ? splines.mid(0, 1) : splines, true);
  if (QAction* action = m_c.commandAction(command)) {
    action->trigger();
  }
}

void SketchPalette::logCleanUp() const {
  if (!uiPlacesLogged()) {
    return;
  }
  // "Palette paletteEditConvertToCurve at x,y" and its neighbour while a
  // linked Convert to Curve is out of date (mitcad#4153), for UI tests.
  for (QAbstractButton* button : {m_editFit, m_unlinkFit}) {
    if (button != nullptr && button->isVisible()) {
      const QPoint center = GlassCard::mapToHost(button, button->rect().center());
      qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(button->objectName()).arg(center.x()).arg(center.y());
    }
  }
  if (!m_cleanUp->isVisible()) {
    return;
  }
  // "Palette paletteCleanUpStale at x,y" (and paletteProjectAgain, when it
  // is offered), for UI tests.
  for (QAbstractButton* button : {m_projectAgain, m_cleanUp}) {
    if (!button->isVisible()) {
      continue;
    }
    const QPoint center = GlassCard::mapToHost(button, button->rect().center());
    qDebug().noquote() << QStringLiteral("Palette %1 at %2,%3").arg(button->objectName()).arg(center.x()).arg(center.y());
  }
}

QSize SketchPalette::minimumSizeHint() const {
  // The scroll area (resizable, no height for width) lays the palette out
  // at max(its viewport, this): at the minimum alone, the sections' rows
  // of buttons were 1 to 2 px below their hint each in the Docked panel and
  // the "…" buttons clipped (mitcad#5568), which an earlier word-wrapped
  // status line had hidden by asking for more.
  QSize least = QWidget::minimumSizeHint();
  least.setHeight(std::max(least.height(), sizeHint().height()));
  return least;
}

QString SketchPalette::statusText() const {
  // (Without the level's icon, mitcad#1040.)
  return QTextDocumentFragment::fromHtml(m_statusHtml).toPlainText().remove(QChar(0xFFFC)).trimmed();
}

} // namespace mitcad::sketch
