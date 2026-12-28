// SPDX-License-Identifier: MIT
#include "ReportDialogs.hpp"

#include <algorithm>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QBuffer>
#include <QButtonGroup>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QCoreApplication>
#include <QDir>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFormLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QKeySequence>
#include <QMainWindow>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QScrollArea>
#include <QScrollBar>
#include <QShowEvent>
#include <QSizePolicy>
#include <QStyle>
#include <QStyleOption>
#include <QStyleOptionGroupBox>
#include <QTimer>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "framework/BusyMark.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Dialogs.hpp"
#include "framework/FitToScreen.hpp"
#include "framework/GlassCard.hpp"
#include "framework/Icons.hpp"
#include "framework/NoticeLevel.hpp"
#include "framework/TestSync.hpp"
#include "framework/Theme.hpp"
#include "framework/UiSizes.hpp"

#include "../platform/MacDialogs.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::report {
namespace {

// A section's text as one log line.
QString oneLine(const QString& text) {
  QString line = text;
  line.replace(QLatin1Char('\n'), QStringLiteral(" | "));
  return line;
}

QPlainTextEdit* textEdit(const QString& text, bool code, QWidget* parent) {
  auto* edit = new QPlainTextEdit(text, parent);
  edit->setTabChangesFocus(true);
  if (code) {
    edit->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    edit->setLineWrapMode(QPlainTextEdit::NoWrap);
  }
  // Long enough to read, up to a few lines more than it has.
  const int lines = std::clamp(static_cast<int>(text.count(QLatin1Char('\n'))) + 2, 3, code ? 12 : 8);
  edit->setFixedHeight(edit->fontMetrics().lineSpacing() * lines + 12);
  return edit;
}

// Where a checkable group box's check box is.
QRect checkBoxRect(const QGroupBox* box) {
  QStyleOptionGroupBox option;
  option.initFrom(box);
  option.text = box->title();
  option.subControls = QStyle::SC_GroupBoxCheckBox | QStyle::SC_GroupBoxLabel | QStyle::SC_GroupBoxFrame;
  option.features = QStyleOptionFrame::None;
  option.lineWidth = 1;
  return box->style()->subControlRect(QStyle::CC_GroupBox, &option, QStyle::SC_GroupBoxCheckBox, box);
}

} // namespace

void logPlace(const QString& what, const QWidget* widget, const QRect& rect) {
  if (!uiPlacesLogged()) {
    return;
  }
  const QPoint global = widget->mapToGlobal(rect.center());
  QPoint at = global;
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (qobject_cast<QMainWindow*>(top) != nullptr) {
      at = top->mapFromGlobal(global);
      break;
    }
  }
  qDebug().noquote() << QStringLiteral("%1 at %2,%3").arg(what).arg(at.x()).arg(at.y());
}

// ---------------------------------------------------------------------------
// The screenshot

ScreenshotView::ScreenshotView(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("reportScreenshot"));
  setCursor(Qt::CrossCursor);
  setMinimumSize(320, 200);
  setToolTip(tr("Drag over the part of the screenshot to keep"));
}

void ScreenshotView::setImage(const QImage& image) {
  m_image = image;
  m_crop = QRect();
  update();
}

QImage ScreenshotView::image() const { return m_crop.isNull() ? m_image : m_image.copy(m_crop); }

void ScreenshotView::setCropRect(const QRect& crop) {
  const QRect bounded = crop.normalized().intersected(m_image.rect());
  m_crop = bounded.width() >= 8 && bounded.height() >= 8 ? bounded : QRect();
  update();
  emit cropped();
}

void ScreenshotView::reset() {
  m_crop = QRect();
  update();
  emit cropped();
}

QSize ScreenshotView::sizeHint() const { return {480, 300}; }

QRect ScreenshotView::shownRect() const {
  if (m_image.isNull()) {
    return {};
  }
  const QSize size = m_image.size().scaled(this->size(), Qt::KeepAspectRatio);
  return {QPoint((width() - size.width()) / 2, (height() - size.height()) / 2), size};
}

QPoint ScreenshotView::toImage(const QPoint& point) const {
  const QRect shown = shownRect();
  if (shown.isEmpty()) {
    return {};
  }
  const double scale = static_cast<double>(m_image.width()) / shown.width();
  const QPoint inside(std::clamp(point.x() - shown.left(), 0, shown.width()),
                      std::clamp(point.y() - shown.top(), 0, shown.height()));
  return {static_cast<int>(inside.x() * scale), static_cast<int>(inside.y() * scale)};
}

void ScreenshotView::logPlace(const QString& name) const {
  if (!uiPlacesLogged()) {
    return;
  }
  const QRect shown = shownRect();
  report::logPlace(QStringLiteral("%1 image").arg(name), this, shown);
  qDebug().noquote() << QStringLiteral("%1 image size %2 %3").arg(name).arg(shown.width()).arg(shown.height());
}

void ScreenshotView::paintEvent(QPaintEvent*) {
  QPainter painter(this);
  const QRect shown = shownRect();
  if (shown.isEmpty()) {
    return;
  }
  painter.drawImage(shown, m_image);
  const double scale = static_cast<double>(shown.width()) / m_image.width();
  const auto toView = [&](const QRect& rect) {
    return QRect(shown.left() + static_cast<int>(rect.left() * scale), shown.top() + static_cast<int>(rect.top() * scale),
                 static_cast<int>(rect.width() * scale), static_cast<int>(rect.height() * scale));
  };
  QRect keep;
  if (m_dragging) {
    keep = QRect(m_from, m_to).normalized().intersected(shown);
  } else if (!m_crop.isNull()) {
    keep = toView(m_crop);
  }
  if (!keep.isNull()) {
    // What is cut away, dimmed.
    QRegion outside(shown);
    outside -= keep;
    painter.setClipRegion(outside);
    painter.fillRect(shown, QColor(0, 0, 0, 120));
    painter.setClipping(false);
    painter.setPen(QPen(palette().highlight().color(), 2));
    painter.drawRect(keep.adjusted(0, 0, -1, -1));
  }
}

void ScreenshotView::mousePressEvent(QMouseEvent* event) {
  if (event->button() != Qt::LeftButton || m_image.isNull()) {
    return;
  }
  m_dragging = true;
  m_from = m_to = event->position().toPoint();
  update();
}

void ScreenshotView::mouseMoveEvent(QMouseEvent* event) {
  if (m_dragging) {
    m_to = event->position().toPoint();
    update();
  }
}

void ScreenshotView::mouseReleaseEvent(QMouseEvent* event) {
  if (!m_dragging || event->button() != Qt::LeftButton) {
    return;
  }
  m_dragging = false;
  m_to = event->position().toPoint();
  const QRect crop = QRect(toImage(m_from), toImage(m_to)).normalized().intersected(m_image.rect());
  // A click, or a drag of a few pixels, keeps the crop as it was.
  if (crop.width() >= 8 && crop.height() >= 8) {
    m_crop = crop;
    qDebug().noquote() << QStringLiteral("Report screenshot cropped to %1x%2").arg(crop.width()).arg(crop.height());
    emit cropped();
  }
  update();
}

// ---------------------------------------------------------------------------
// The form's parts (docs/ui-conventions.md: Colors, Spacing, Corners,
// Typography, Icons)

namespace {

QColor roleOf(ColorRole role, const QWidget* widget) { return themeColor(role, widget->palette()); }

// A font at a factor of the widget's (Typography: 1.0 body, 0.85 dim lines
// and section headings).
QFont scaledFont(const QFont& base, double factor, bool demiBold) {
  QFont font = base;
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * factor);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(std::max(1, qRound(font.pixelSize() * factor)));
  }
  if (demiBold) {
    font.setWeight(QFont::DemiBold);
  }
  return font;
}

void setFontOf(QWidget* widget, double factor, bool demiBold) {
  widget->setFont(scaledFont(widget->font(), factor, demiBold));
}

// A dim line (TextSecondary, never a lowered opacity).
QLabel* dimLabel(const QString& text, double factor, QWidget* parent) {
  auto* label = new QLabel(text, parent);
  label->setWordWrap(true);
  setFontOf(label, factor, false);
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

// A flat section heading: sentence case, 0.85, DemiBold, TextSecondary.
QLabel* sectionHeading(const QString& text, QWidget* parent) {
  auto* label = new QLabel(text, parent);
  setFontOf(label, 0.85, true);
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

// The clipboard holds a picture (mitcad#4354): an image (a system tool's
// screenshot, as Qt offers it on every platform) or the bytes of an image
// type (image/png and the like). Nothing is decoded.
bool clipboardHasImage() {
  const QClipboard* clipboard = QGuiApplication::clipboard();
  const QMimeData* data = clipboard != nullptr ? clipboard->mimeData() : nullptr;
  if (data == nullptr) {
    return false;
  }
  if (data->hasImage()) {
    return true;
  }
  const QStringList formats = data->formats();
  return std::any_of(formats.cbegin(), formats.cend(),
                     [](const QString& format) { return format.startsWith(QLatin1String("image/")); });
}

// The clipboard's picture, decoded; null when it holds none that reads.
QImage clipboardImage() {
  const QClipboard* clipboard = QGuiApplication::clipboard();
  const QMimeData* data = clipboard != nullptr ? clipboard->mimeData() : nullptr;
  if (data == nullptr) {
    return QImage();
  }
  if (data->hasImage()) {
    const QImage image = qvariant_cast<QImage>(data->imageData());
    if (!image.isNull()) {
      return image;
    }
  }
  const QStringList formats = data->formats();
  for (const QString& format : formats) {
    if (format.startsWith(QLatin1String("image/"))) {
      const QImage image = QImage::fromData(data->data(format));
      if (!image.isNull()) {
        return image;
      }
    }
  }
  return QImage();
}

// The screenshot's size as the PNG it is sent as (mitcad#4354), or 0 when
// it surely fits `limit`: its pixels as they are and a margin are less, so
// that only a picture that may not fit is encoded to measure it.
qint64 screenshotBytesOver(const QImage& image, qint64 limit) {
  const qint64 most = qint64(image.width()) * qint64(image.height()) * 4 + 1024 * 1024;
  if (most <= limit) {
    return 0;
  }
  QByteArray png;
  QBuffer buffer(&png);
  if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
    return 0;
  }
  return png.size();
}

// A field's label above it.
QLabel* fieldLabel(const QString& text, QWidget* parent) {
  auto* label = new QLabel(text, parent);
  setFontOf(label, 1.0, true);
  return label;
}

// The flag that draws a name's mnemonic as the style does (underlined, or
// hidden until Alt is held).
int mnemonicFlag(const QWidget* widget) {
  QStyleOption option;
  option.initFrom(widget);
  return widget->style()->styleHint(QStyle::SH_UnderlineShortcut, &option, widget) != 0 ? Qt::TextShowMnemonic
                                                                                      : Qt::TextHideMnemonic;
}

// Removes a layout's items, their widgets later (one may be the sender of
// the signal that rebuilds it).
void clearLayout(QLayout* layout) {
  while (QLayoutItem* item = layout->takeAt(0)) {
    if (QWidget* widget = item->widget()) {
      widget->hide();
      widget->deleteLater();
    } else if (QLayout* child = item->layout()) {
      clearLayout(child);
    }
    delete item;
  }
}

// A box of the control radius: a faint fill (the strip that says where the
// report goes, a file's chip) or a hairline outline on the fields' colour
// (the similar reports).
class FormBox : public QWidget {
public:
  enum class Look { Fill, Outline };

  FormBox(Look look, QWidget* parent) : QWidget(parent), m_look(look) {}

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    if (m_look == Look::Fill) {
      // A translucent tint of the text, as a hover's but fainter.
      QColor fill = roleOf(ColorRole::Text, this);
      fill.setAlphaF(0.06f);
      painter.setPen(Qt::NoPen);
      painter.setBrush(fill);
    } else {
      painter.setPen(QPen(roleOf(ColorRole::Line, this), 1));
      painter.setBrush(roleOf(ColorRole::Window, this));
    }
    painter.drawRoundedRect(box, kControlRadius, kControlRadius);
  }

private:
  Look m_look;
};

// A link: the accent's text, underlined under the pointer (My Reports).
class LinkButton : public QAbstractButton {
public:
  LinkButton(const QString& text, QWidget* parent) : QAbstractButton(parent) {
    setText(text);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return {metrics.horizontalAdvance(QString(text()).remove(QLatin1Char('&'))) + 8, metrics.height() + 4};
  }

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::HoverEnter || event->type() == QEvent::HoverLeave) {
      update();
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    QFont linkFont = font();
    linkFont.setUnderline(underMouse() && isEnabled());
    painter.setFont(linkFont);
    painter.setPen(isEnabled() ? accentColor(palette()) : palette().color(QPalette::Disabled, QPalette::WindowText));
    painter.drawText(rect().adjusted(4, 0, -4, 0), Qt::AlignLeft | Qt::AlignVCenter | mnemonicFlag(this), text());
    if (hasFocus()) {
      painter.setPen(QPen(accentColor(palette()), 1));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), kControlRadius, kControlRadius);
    }
  }
};

// The tiles' spaces (multiples of 4).
constexpr int kTilePad = 12;      // at the sides; a kind's tile also above and below
constexpr int kTileRowPad = 8;    // above and below a toggle's or a compact tile
constexpr int kTileGap = 8;       // between the icon and the texts
constexpr int kTileLineGap = 4;   // between the name and the line
constexpr int kCheckMark = 16;    // a toggle's check mark

} // namespace

ChoiceTile::ChoiceTile(Kind kind, const QString& iconName, const QString& name, const QString& line,
                       QWidget* parent)
    : QAbstractButton(parent), m_kind(kind), m_icon(iconName), m_line(line) {
  setText(name);
  setCheckable(true);
  setAttribute(Qt::WA_Hover);
  setFocusPolicy(Qt::StrongFocus);
  setAccessibleDescription(line);
  QSizePolicy policy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  policy.setHeightForWidth(true);
  setSizePolicy(policy);
}

void ChoiceTile::setLine(const QString& line) {
  m_line = line;
  setAccessibleDescription(line);
  updateGeometry();
  update();
}

void ChoiceTile::setCompact(bool compact) {
  m_compact = compact;
  updateGeometry();
  update();
}

int ChoiceTile::iconSize() const { return uiIconSize(m_kind == Kind::Choice ? 24 : 18); }

QFont ChoiceTile::nameFont() const { return scaledFont(font(), 1.0, m_kind == Kind::Choice); }

QFont ChoiceTile::lineFont() const { return scaledFont(font(), 0.85, false); }

int ChoiceTile::textWidth(int width) const {
  if (m_kind == Kind::Choice && !m_compact) {
    return std::max(16, width - 2 * kTilePad);
  }
  const int mark = m_kind == Kind::Toggle ? kTileGap + kCheckMark : 0;
  return std::max(16, width - 2 * kTilePad - iconSize() - kTileGap - mark);
}

int ChoiceTile::heightForWidth(int width) const {
  const QFontMetrics names(nameFont());
  const QFontMetrics lines(lineFont());
  const QString line = shownLine();
  if (m_kind == Kind::Choice && !m_compact) {
    int height = kTilePad + iconSize() + kTileGap + names.height() + kTilePad;
    if (!line.isEmpty()) {
      height += kTileLineGap +
                lines.boundingRect(QRect(0, 0, textWidth(width), 10000), Qt::TextWordWrap, line).height();
    }
    return height;
  }
  // One row: the icon beside the name (and a toggle's line, one line).
  const int texts = names.height() + (line.isEmpty() ? 0 : lines.height());
  return 2 * kTileRowPad + std::max(iconSize(), texts);
}

QSize ChoiceTile::sizeHint() const {
  const int width = m_kind == Kind::Choice ? 176 : 240;
  return {width, heightForWidth(width)};
}

QSize ChoiceTile::minimumSizeHint() const {
  const int width = m_kind == Kind::Choice ? 136 : 180;
  return {width, heightForWidth(width)};
}

bool ChoiceTile::event(QEvent* event) {
  switch (event->type()) {
  case QEvent::HoverEnter:
  case QEvent::HoverLeave:
    update();
    break;
  case QEvent::FontChange:
  case QEvent::StyleChange:
    updateGeometry();
    break;
  default:
    break;
  }
  return QAbstractButton::event(event);
}

void ChoiceTile::paintEvent(QPaintEvent*) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const bool enabled = isEnabled();
  const bool on = isChecked();
  const bool hovered = underMouse() && enabled;
  const QColor accent = accentColor(palette());
  // The box: the fields' colour; a chosen kind and the pointer over a tile
  // the hover fill; disabled no fill. Checked, the accent's outline (the
  // focus thickens it).
  QColor fill = roleOf(ColorRole::Window, this);
  if (!enabled) {
    fill = Qt::transparent;
  } else if ((on && m_kind == Kind::Choice) || hovered || isDown()) {
    fill = roleOf(ColorRole::HoverFill, this);
  }
  qreal outline = on && enabled ? 1.5 : 1.0;
  if (hasFocus()) {
    outline += 1.0;
  }
  const QColor border = enabled && (on || hasFocus()) ? accent : roleOf(ColorRole::Line, this);
  const qreal inset = outline / 2;
  painter.setPen(QPen(border, outline));
  painter.setBrush(fill);
  painter.drawRoundedRect(QRectF(rect()).adjusted(inset, inset, -inset, -inset), kControlRadius, kControlRadius);

  const QColor ink = enabled ? roleOf(ColorRole::Text, this) : palette().color(QPalette::Disabled, QPalette::WindowText);
  const QColor dimInk = enabled ? roleOf(ColorRole::TextSecondary, this) : ink;
  const QIcon::Mode mode = enabled ? QIcon::Normal : QIcon::Disabled;
  const QFont names = nameFont();
  const QFont lines = lineFont();
  const QFontMetrics nameMetrics(names);
  const QFontMetrics lineMetrics(lines);
  const int glyph = iconSize();
  const int room = textWidth(width());
  const QString line = shownLine();
  const int mnemonic = mnemonicFlag(this);
  if (m_kind == Kind::Choice && !m_compact) {
    // The icon above the name and the line.
    themeIcon(m_icon).paint(&painter, QRect(kTilePad, kTilePad, glyph, glyph), Qt::AlignCenter, mode);
    int top = kTilePad + glyph + kTileGap;
    painter.setFont(names);
    painter.setPen(ink);
    painter.drawText(QRect(kTilePad, top, room, nameMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter | mnemonic,
                     text());
    top += nameMetrics.height() + kTileLineGap;
    if (!line.isEmpty()) {
      painter.setFont(lines);
      painter.setPen(dimInk);
      painter.drawText(QRect(kTilePad, top, room, height() - top - kTilePad), Qt::AlignLeft | Qt::AlignTop |
                       Qt::TextWordWrap, line);
    }
    return;
  }
  // One row: the icon, the name (and a toggle's line), a toggle's check.
  themeIcon(m_icon).paint(&painter, QRect(kTilePad, (height() - glyph) / 2, glyph, glyph), Qt::AlignCenter, mode);
  const int left = kTilePad + glyph + kTileGap;
  const int texts = nameMetrics.height() + (line.isEmpty() ? 0 : lineMetrics.height());
  int top = (height() - texts) / 2;
  painter.setFont(names);
  painter.setPen(ink);
  painter.drawText(QRect(left, top, room, nameMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter | mnemonic, text());
  top += nameMetrics.height();
  if (!line.isEmpty()) {
    painter.setFont(lines);
    painter.setPen(dimInk);
    painter.drawText(QRect(left, top, room, lineMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter,
                     lineMetrics.elidedText(line, Qt::ElideRight, room));
  }
  if (m_kind == Kind::Toggle && on) {
    // The check mark in the accent, drawn in the icons' 24 grid.
    const int mark = uiIconSize(kCheckMark);
    const QRectF box(width() - kTilePad - mark, (height() - mark) / 2.0, mark, mark);
    const qreal scale = box.width() / 24.0;
    QPainterPath check;
    check.moveTo(box.left() + 5 * scale, box.top() + 12.5 * scale);
    check.lineTo(box.left() + 9.5 * scale, box.top() + 17 * scale);
    check.lineTo(box.left() + 19 * scale, box.top() + 7.5 * scale);
    painter.setPen(QPen(enabled ? accent : ink, 2 * scale, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter.setBrush(Qt::NoBrush);
    painter.drawPath(check);
  }
}

// ---------------------------------------------------------------------------
// Help > Send Feedback

FeedbackDialog::FeedbackDialog(const QImage& screenshot, bool designOpen,
                               std::function<bool(const Feedback&)> preview, QWidget* parent, FeedbackCloud cloud,
                               FeedbackStart start)
    : QDialog(parent), m_preview(std::move(preview)), m_start(start), m_designOpen(designOpen),
      m_cloud(std::move(cloud)) {
  const bool region = start == FeedbackStart::Region;
  setObjectName(QStringLiteral("feedbackDialog"));
  // Everything above Preview… and Cancel in one scrolling body
  // (mitcad#3968): on a screen too low for the form (a screenshot's crop
  // view shown, similar reports found) the body scrolls and the buttons
  // stay in sight below it (fitForm). Where the screen has room it looks
  // as before: the body's margins and spacing are the form's, and the
  // scroll bar is not shown.
  auto* outer = new QVBoxLayout(this);
  outer->setContentsMargins(0, 0, 0, 0);
  outer->setSpacing(0);
  auto* scroll = new FittingScrollArea(this);
  scroll->setObjectName(QStringLiteral("feedbackBody"));
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  // Never sideways: fitForm keeps the body's width beside the scroll bar.
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  m_scroll = scroll;
  m_body = new QWidget;
  auto* layout = new QVBoxLayout(m_body);
  layout->setContentsMargins(20, 16, 20, 16);
  layout->setSpacing(16);
  scroll->setWidget(m_body);
  // The dialog's own background under the form, as without the scroll
  // area (setWidget turns the filling on).
  m_body->setAutoFillBackground(false);
  scroll->viewport()->setAutoFillBackground(false);
  outer->addWidget(scroll, 1);

  // The header: the icon, the title and one line under it.
  auto* header = new QHBoxLayout;
  header->setSpacing(12);
  auto* icon = new QLabel(this);
  icon->setPixmap(themeIcon(QStringLiteral("feedback")).pixmap(uiIconSize(32, 32)));
  header->addWidget(icon, 0, Qt::AlignTop);
  auto* titles = new QVBoxLayout;
  titles->setSpacing(0);
  auto* title = new QLabel(tr("Send Feedback"), this);
  title->setObjectName(QStringLiteral("feedbackTitle"));
  setFontOf(title, 1.15, true);
  titles->addWidget(title);
  // Its text, the window's title and the other texts that follow the route
  // are showAudience's.
  m_subtitle = dimLabel(QString(), 0.92, this);
  m_subtitle->setObjectName(QStringLiteral("feedbackSubtitle"));
  titles->addWidget(m_subtitle);
  header->addLayout(titles, 1);
  layout->addLayout(header);

  // The kind: four tiles, one chosen (an exclusive group: the arrow keys
  // move the choice).
  auto* kindRow = new QHBoxLayout;
  kindRow->setSpacing(8);
  m_kinds = new QButtonGroup(this);
  m_kinds->setExclusive(true);
  const auto addKind = [&](const QString& kind, const QString& iconName, const QString& object, const QString& name,
                           const QString& line) {
    auto* tile = new ChoiceTile(ChoiceTile::Kind::Choice, iconName, name, line, this);
    tile->setObjectName(object);
    tile->setProperty("feedbackKind", kind);
    m_kinds->addButton(tile);
    m_kindTiles << tile;
    kindRow->addWidget(tile);
  };
  // The report kinds (mitcad#2563), as the issue tracker sorts reports,
  // each with its definition under its name, and MitCad Cloud's Question.
  addKind(QStringLiteral("bug"), QStringLiteral("feedback-bug"), QStringLiteral("feedbackKindBug"), tr("&Bug"),
          tr("Something is broken"));
  addKind(QStringLiteral("tweak"), QStringLiteral("feedback-tweak"), QStringLiteral("feedbackKindTweak"),
          tr("&Tweak"), tr("Changes how an existing tool works"));
  addKind(QStringLiteral("feature"), QStringLiteral("feedback-wish"), QStringLiteral("feedbackKindFeature"),
          tr("Feat&ure"), tr("Makes a wholly new tool in MitCad"));
  // A question (mitcad#2725, the service's kind question): answered with a
  // reply, never a ticket.
  addKind(QStringLiteral("question"), QStringLiteral("feedback-question"), QStringLiteral("feedbackKindQuestion"),
          tr("&Question"), tr("Ask how something works; the answer comes as a reply"));
  m_kindTiles.first()->setChecked(true);
  layout->addLayout(kindRow);

  // The summary and the description, their labels above them.
  auto* summaryBlock = new QVBoxLayout;
  summaryBlock->setSpacing(4);
  auto* summaryLabel = fieldLabel(tr("&Summary"), this);
  m_summary = new QLineEdit(this);
  m_summary->setObjectName(QStringLiteral("feedbackSummary"));
  m_summary->setPlaceholderText(tr("A short title"));
  // The form's own limit, which Refine with AI's fill keeps (mitcad#2626).
  m_summary->setMaxLength(feedback_refine::kMaxSummary);
  summaryLabel->setBuddy(m_summary);
  summaryBlock->addWidget(summaryLabel);
  summaryBlock->addWidget(m_summary);
  layout->addLayout(summaryBlock);

  // MitCad Cloud: the reports like the summary, with Me Too (shown when
  // there are some).
  auto* similar = new FormBox(FormBox::Look::Outline, this);
  similar->setObjectName(QStringLiteral("feedbackSimilar"));
  auto* similarColumn = new QVBoxLayout(similar);
  similarColumn->setContentsMargins(12, 8, 12, 8);
  similarColumn->setSpacing(8);
  similarColumn->addWidget(sectionHeading(tr("Already reported"), similar));
  m_similarLayout = new QVBoxLayout;
  m_similarLayout->setSpacing(4);
  similarColumn->addLayout(m_similarLayout);
  similar->setVisible(false);
  m_similar = similar;
  layout->addWidget(similar);

  auto* descriptionBlock = new QVBoxLayout;
  descriptionBlock->setSpacing(4);
  m_descriptionLabel = fieldLabel(QString(), this);
  m_description = new QPlainTextEdit(this);
  m_description->setObjectName(QStringLiteral("feedbackDescription"));
  m_description->setTabChangesFocus(true);
  m_description->setMinimumHeight(m_description->fontMetrics().lineSpacing() * 4 + 16);
  m_descriptionLabel->setBuddy(m_description);
  // Refine with AI beside the description's label (mitcad#2626), shown for
  // a tweak or a feature while the chat's agent takes a message
  // (updateRefine).
  m_refine = new QPushButton(themeIcon(QStringLiteral("assistant-chat")), tr("Refine with AI"), this);
  m_refine->setObjectName(QStringLiteral("feedbackRefine"));
  m_refine->setIconSize(uiIconSize(16, 16));
  m_refine->setAutoDefault(false);
  m_refine->setToolTip(tr("The chat's AI asks what is missing and fills in the request; you send it"));
  m_refine->hide();
  connect(m_refine, &QPushButton::clicked, this, &FeedbackDialog::refineWithAi);
  auto* descriptionHead = new QHBoxLayout;
  descriptionHead->setSpacing(6);
  descriptionHead->addWidget(m_descriptionLabel);
  descriptionHead->addStretch(1);
  descriptionHead->addWidget(m_refine);
  descriptionBlock->addLayout(descriptionHead);
  descriptionBlock->addWidget(m_description, 1);
  // The note after the AI's fill, gone with the user's first edit.
  m_refineNote = dimLabel(tr("Refined with the AI: check it before you send."), 0.92, this);
  m_refineNote->setObjectName(QStringLiteral("feedbackRefineNote"));
  m_refineNote->hide();
  descriptionBlock->addWidget(m_refineNote);
  connect(m_summary, &QLineEdit::textChanged, this, &FeedbackDialog::fieldChanged);
  connect(m_description, &QPlainTextEdit::textChanged, this, &FeedbackDialog::fieldChanged);
  // The contact, compact under the description.
  auto* contactRow = new QHBoxLayout;
  contactRow->setSpacing(8);
  auto* contactLabel = new QLabel(tr("C&ontact:"), this);
  m_contact = new QLineEdit(this);
  m_contact->setObjectName(QStringLiteral("feedbackContact"));
  contactLabel->setBuddy(m_contact);
  contactRow->addWidget(contactLabel);
  contactRow->addWidget(m_contact, 1);
  descriptionBlock->addSpacing(4);
  descriptionBlock->addLayout(contactRow);
  layout->addLayout(descriptionBlock, 1);
  connect(m_kinds, &QButtonGroup::buttonToggled, this, [this](QAbstractButton* button, bool on) {
    if (on) {
      kindChosen(button->property("feedbackKind").toString());
    }
  });
  kindChosen(QStringLiteral("bug"));

  // Attach: a flat heading and four toggles in two columns (five with the
  // imported file, mitcad#4670).
  auto* attach = new QVBoxLayout;
  attach->setSpacing(8);
  attach->addWidget(sectionHeading(tr("Attach"), this));
  auto* tiles = new QGridLayout;
  tiles->setHorizontalSpacing(8);
  tiles->setVerticalSpacing(8);
  m_diagnostics = new ChoiceTile(ChoiceTile::Kind::Toggle, QStringLiteral("attach-diagnostics"), tr("&Diagnostics"),
                                 QString(), this);
  m_diagnostics->setObjectName(QStringLiteral("feedbackDiagnostics"));
  m_diagnostics->setToolTip(tr("MitCad's version, the system and the graphics"));
  m_diagnostics->setChecked(true);
  m_screenshot =
      new ChoiceTile(ChoiceTile::Kind::Toggle, QStringLiteral("attach-screenshot"), tr("S&creenshot"), QString(), this);
  m_screenshot->setObjectName(QStringLiteral("feedbackScreenshot"));
  m_screenshot->setToolTip(region ? tr("A screenshot of the region you dragged over; drag over the part to keep")
                                  : tr("A screenshot of the window; drag over the part to keep"));
  m_screenshot->setEnabled(!screenshot.isNull());
  // Include the design (mitcad#1795): off, offered while a design is open.
  m_design =
      new ChoiceTile(ChoiceTile::Kind::Toggle, QStringLiteral("attach-design"), tr("The desi&gn"), QString(), this);
  m_design->setObjectName(QStringLiteral("feedbackDesign"));
  m_design->setEnabled(designOpen);
  connect(m_design, &QAbstractButton::toggled, this, [](bool on) {
    qInfo().noquote() << QStringLiteral("Feedback design %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  // Include the logs (mitcad#1896): off; this session's log and the
  // previous session's, files on this computer until the user attaches them.
  m_logs = new ChoiceTile(ChoiceTile::Kind::Toggle, QStringLiteral("attach-logs"), tr("&Logs"), QString(), this);
  m_logs->setObjectName(QStringLiteral("feedbackLogs"));
  connect(m_logs, &QAbstractButton::toggled, this, [](bool on) {
    qInfo().noquote() << QStringLiteral("Feedback logs %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  // The imported file (mitcad#4670): shown by setImportedFile while the
  // open design came from an import, under The design.
  m_imported = new ChoiceTile(ChoiceTile::Kind::Toggle, QStringLiteral("attach-imported"), tr("The i&mported file"),
                              QString(), this);
  m_imported->setObjectName(QStringLiteral("feedbackImported"));
  m_imported->setVisible(false);
  m_imported->setEnabled(false);
  connect(m_imported, &QAbstractButton::toggled, this, [](bool on) {
    qInfo().noquote() << QStringLiteral("Feedback imported file %1")
                             .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  tiles->addWidget(m_diagnostics, 0, 0);
  tiles->addWidget(m_screenshot, 0, 1);
  tiles->addWidget(m_design, 1, 0);
  tiles->addWidget(m_logs, 1, 1);
  tiles->addWidget(m_imported, 2, 0);
  tiles->setColumnStretch(0, 1);
  tiles->setColumnStretch(1, 1);
  attach->addLayout(tiles);
  // A region's screenshot that came out empty (mitcad#3961): said in the
  // warning's box under the tiles, with Try Again, instead of attaching it.
  m_emptyRow = new QWidget(this);
  m_emptyRow->setObjectName(QStringLiteral("feedbackScreenshotEmpty"));
  auto* emptyLayout = new QHBoxLayout(m_emptyRow);
  emptyLayout->setContentsMargins(0, 0, 0, 0);
  emptyLayout->setSpacing(8);
  const QString emptyMessage =
      tr("The screenshot came out empty, so it is not attached. Try again, or send the report without it.");
  auto* emptyText = new QLabel(noticeHtml(NoticeLevel::Warning, emptyMessage, palette()), m_emptyRow);
  emptyText->setObjectName(QStringLiteral("feedbackScreenshotEmptyText"));
  emptyText->setTextFormat(Qt::RichText);
  emptyText->setWordWrap(true);
  emptyText->setAccessibleName(noticeLevelText(NoticeLevel::Warning, emptyMessage));
  setWarningStyleSheet(emptyText, QStringLiteral("color: %1; background: %2; padding: 4px; border-radius: 3px;"),
                       ColorRole::WarningFill);
  emptyLayout->addWidget(emptyText, 1);
  auto* again = new QPushButton(tr("Tr&y Again"), m_emptyRow);
  again->setObjectName(QStringLiteral("feedbackRegionAgain"));
  again->setToolTip(tr("Drag over the region again; the form keeps what you wrote"));
  again->setAutoDefault(false);
  emptyLayout->addWidget(again, 0, Qt::AlignTop);
  connect(again, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Feedback: Try Again for the region's screenshot");
    emit regionAgain();
  });
  m_emptyRow->setVisible(false);
  attach->addWidget(m_emptyRow);
  // The screenshot's crop view under the tiles while Screenshot is on.
  m_viewRow = new QWidget(this);
  auto* viewLayout = new QHBoxLayout(m_viewRow);
  viewLayout->setContentsMargins(0, 0, 0, 0);
  viewLayout->setSpacing(8);
  m_view = new ScreenshotView(m_viewRow);
  m_view->setImage(screenshot);
  viewLayout->addWidget(m_view, 1);
  // The image is the region itself for a region's form (mitcad#2616): the
  // reset goes back to it, not to the window.
  auto* reset = new QPushButton(region ? tr("Whol&e Region") : tr("Whol&e Window"), m_viewRow);
  reset->setObjectName(QStringLiteral("feedbackWholeWindow"));
  reset->setToolTip(tr("Undo the crop"));
  reset->setAutoDefault(false);
  viewLayout->addWidget(reset, 0, Qt::AlignTop);
  connect(reset, &QPushButton::clicked, m_view, &ScreenshotView::reset);
  m_reset = reset;
  m_viewRow->setVisible(false);
  attach->addWidget(m_viewRow, 1);
  // MitCad Cloud: Add Files… and the files added as removable chips.
  m_filesRow = new QWidget(this);
  auto* filesLayout = new QHBoxLayout(m_filesRow);
  filesLayout->setContentsMargins(0, 0, 0, 0);
  filesLayout->setSpacing(8);
  auto* addFiles = new QPushButton(themeIcon(QStringLiteral("attach-add")), tr("Add &Files…"), m_filesRow);
  addFiles->setObjectName(QStringLiteral("feedbackAddFiles"));
  addFiles->setIconSize(uiIconSize(16, 16));
  addFiles->setAutoDefault(false);
  addFiles->setToolTip(tr("Attach other files that show the problem: an exported model, a picture"));
  connect(addFiles, &QPushButton::clicked, this, &FeedbackDialog::pickFiles);
  filesLayout->addWidget(addFiles, 0, Qt::AlignTop);
  m_addFiles = addFiles;
  // Paste Image (mitcad#4354), on every route: a picture copied to the
  // clipboard (the system's screenshot tool takes menus, dialogs and other
  // windows the window's grab does not) as the screenshot. Disabled while
  // the clipboard holds no picture; the Paste key does the same while no
  // text field has the keyboard (a text field keeps its own Paste).
  m_paste = new QPushButton(themeIcon(QStringLiteral("paste")), tr("Paste &Image"), m_filesRow);
  m_paste->setObjectName(QStringLiteral("feedbackPasteImage"));
  m_paste->setIconSize(uiIconSize(16, 16));
  m_paste->setAutoDefault(false);
  connect(m_paste, &QPushButton::clicked, this, [this] { pasteImage(QStringLiteral("the button")); });
  filesLayout->addWidget(m_paste, 0, Qt::AlignTop);
  auto* pasteKey = new QAction(tr("Paste Image"), this);
  pasteKey->setObjectName(QStringLiteral("feedbackPasteImageKey"));
  pasteKey->setShortcut(QKeySequence::Paste);
  // The form is a window of its own: the key is the form's only, never the
  // main window's Paste (a text field takes it first, as its own Paste).
  pasteKey->setShortcutContext(Qt::WindowShortcut);
  connect(pasteKey, &QAction::triggered, this, [this] { pasteImage(QStringLiteral("the key")); });
  addAction(pasteKey);
  if (QClipboard* clipboard = QGuiApplication::clipboard()) {
    connect(clipboard, &QClipboard::dataChanged, this, &FeedbackDialog::updatePaste);
  }
  m_filesBox = new QWidget(m_filesRow);
  m_filesBox->setObjectName(QStringLiteral("feedbackFiles"));
  auto* chips = new QGridLayout(m_filesBox);
  chips->setContentsMargins(0, 0, 0, 0);
  chips->setSpacing(4);
  filesLayout->addWidget(m_filesBox, 1);
  // The buttons at their own width while the chips are hidden.
  filesLayout->addStretch(0);
  // MitCad Cloud's Add Files… and chips shown with it (setUpCloud).
  m_addFiles->setVisible(false);
  m_filesBox->setVisible(false);
  attach->addWidget(m_filesRow);
  updatePaste();
  layout->addLayout(attach, 1);

  // Where the report goes: one strip above the buttons.
  auto* route = new FormBox(FormBox::Look::Fill, this);
  route->setObjectName(QStringLiteral("feedbackRoute"));
  auto* routeLayout = new QHBoxLayout(route);
  routeLayout->setContentsMargins(12, 8, 12, 8);
  routeLayout->setSpacing(8);
  m_route = route;
  layout->addWidget(route);

  connect(m_screenshot, &QAbstractButton::toggled, this, [this](bool on) {
    m_viewRow->setVisible(on);
    fitForm();
    if (on) {
      TestSync::singleShot(100, this, [this] {
        m_view->logPlace(QStringLiteral("Feedback screenshot"));
        qDebug().noquote() << QStringLiteral("Feedback screenshot %1x%2")
                                  .arg(m_view->image().width())
                                  .arg(m_view->image().height());
      });
    }
  });

  // MitCad Cloud (mitcad#1961): signed in, the report goes there with its
  // files; signed out (or the cloud off, mitcad#2322), Sign In… and Send
  // Without an Account (mitcad-cloud#36) in the strip beside the tracker's
  // path.
  showAudience();
  if (!m_cloud.account.isEmpty()) {
    setUpCloud(m_cloud.account);
    qInfo().noquote() << QStringLiteral("Feedback: to MitCad Cloud as %1").arg(m_cloud.account);
  } else {
    showRoute();
  }

  auto* buttons = new QDialogButtonBox(this);
  QPushButton* previewButton = buttons->addButton(tr("&Preview…"), QDialogButtonBox::AcceptRole);
  previewButton->setDefault(true);
  previewButton->setToolTip(tr("See and edit everything the report contains before sending it"));
  m_previewButton = previewButton;
  buttons->addButton(QDialogButtonBox::Cancel);
  // Preview keeps the form open; it closes once the report is sent.
  connect(buttons, &QDialogButtonBox::accepted, this, &FeedbackDialog::preview);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  // Below the scrolling body, as far from the form above as the form's
  // spacing (the body's bottom margin) and from the dialog's edges as its
  // margins.
  m_buttonRow = new QWidget(this);
  m_buttonRow->setObjectName(QStringLiteral("feedbackButtons"));
  auto* buttonLayout = new QHBoxLayout(m_buttonRow);
  buttonLayout->setContentsMargins(20, 0, 20, 16);
  buttonLayout->setSpacing(8);
  // The wait for MitCad Cloud in words before the buttons (mitcad#7148), its
  // room kept while it is hidden, as the mark's is: the buttons stay at the
  // row's end where they are.
  m_waiting = new BusyMark(m_buttonRow);
  m_waiting->setObjectName(QStringLiteral("feedbackWaiting"));
  m_waitingText = dimLabel(tr("Waiting for MitCad Cloud…"), 0.92, m_buttonRow);
  m_waitingText->setObjectName(QStringLiteral("feedbackWaitingText"));
  m_waitingText->setWordWrap(false);
  QSizePolicy waitingPolicy = m_waitingText->sizePolicy();
  waitingPolicy.setRetainSizeWhenHidden(true);
  m_waitingText->setSizePolicy(waitingPolicy);
  m_waitingText->hide();
  connect(m_waiting, &BusyMark::shownChanged, this, [this](bool on, qint64 ms) {
    m_waitingText->setVisible(on);
    qInfo().noquote() << (on ? QStringLiteral("Send Feedback: waiting text shown after %1 ms: %2")
                                   .arg(ms)
                                   .arg(m_waitingText->text())
                             : QStringLiteral("Send Feedback: waiting text hidden after %1 ms").arg(ms));
  });
  buttons->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  buttonLayout->addStretch(1);
  buttonLayout->addWidget(m_waiting, 0, Qt::AlignVCenter);
  buttonLayout->addWidget(m_waitingText, 0, Qt::AlignVCenter);
  buttonLayout->addWidget(buttons);
  outer->addWidget(m_buttonRow);
  if (region) {
    // A region's report (mitcad#2616): a bug, with the region's screenshot
    // shown, and the description ready for what is wrong there.
    m_kindTiles.first()->setChecked(true);
    m_screenshot->setChecked(!screenshot.isNull());
    m_description->setFocus();
    qInfo().noquote() << QStringLiteral("Feedback form for a region: kind %1, screenshot %2, the description has "
                                        "the keyboard")
                             .arg(kind(), m_screenshot->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  } else {
    m_summary->setFocus();
  }
  resize(600, 1);
  fitForm();
}

void FeedbackDialog::fitForm() {
  if (m_body == nullptr || m_buttonRow == nullptr) {
    return;
  }
  // The layout changes not handled yet (a row just shown or hidden) count.
  QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  const int bar = m_scroll->verticalScrollBar()->sizeHint().width();
  // Twice at most: once more when the body starts or stops scrolling, as
  // the scroll bar takes its width from the body.
  for (int pass = 0; pass < 2; ++pass) {
    const int beside = m_scrolls ? bar : 0;
    // Never narrower than the body's contents (the kinds' tiles side by
    // side), the scroll bar beside them while it shows.
    m_scroll->setMinimumWidth(m_body->minimumSizeHint().width() + beside);
    m_body->layout()->activate();
    layout()->activate();
    const int width = this->width();
    const int body = std::max(m_body->minimumSizeHint().height(), m_body->heightForWidth(width - beside));
    const int wanted = body + m_buttonRow->sizeHint().height();
    fitWindowToSize(this, QSize(width, wanted));
    const bool scrolls = height() < wanted;
    if (scrolls == m_scrolls) {
      break;
    }
    m_scrolls = scrolls;
    qInfo().noquote() << (scrolls ? QStringLiteral("Send Feedback: the form scrolls to fit the screen")
                                  : QStringLiteral("Send Feedback: the whole form fits the screen"));
  }
}

void FeedbackDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  if (testAttribute(Qt::WA_DontShowOnScreen)) {
    return;
  }
  // The window frame is known once shown (before, room is kept for a
  // typical one), and on some systems only a moment later.
  fitForm();
  keepWindowOnScreen(this);
  TestSync::singleShot(100, this, [this] {
    if (isVisible()) {
      fitForm();
    }
  });
}

void FeedbackDialog::kindChosen(const QString& kind) {
  QString label;
  QString placeholder;
  if (kind == QLatin1String("feature")) {
    label = tr("What would &help");
    placeholder = tr("What you would like, and what you would use it for");
  } else if (kind == QLatin1String("tweak")) {
    label = tr("What should &work differently");
    placeholder = tr("The tool, what it does now, and what it should do instead");
  } else if (kind == QLatin1String("question")) {
    label = tr("What you want to &know");
    placeholder = tr("What you want to do in MitCad, and what you tried");
  } else {
    label = tr("What &happened");
    placeholder = tr("What you did, what you expected, and what happened instead");
  }
  m_descriptionLabel->setText(label);
  m_description->setPlaceholderText(placeholder);
  qInfo().noquote() << QStringLiteral("Feedback kind: %1, description '%2'")
                           .arg(kind, QString(label).remove(QLatin1Char('&')));
  // Refine with AI only for a tweak or a feature (mitcad#2626).
  updateRefine();
}

QString FeedbackDialog::kind() const {
  const QAbstractButton* chosen = m_kinds->checkedButton();
  return chosen != nullptr ? chosen->property("feedbackKind").toString() : QStringLiteral("bug");
}

void FeedbackDialog::setAi(FeedbackAi ai) {
  m_ai = std::move(ai);
  updateRefine();
}

void FeedbackDialog::aiStateChanged() { updateRefine(); }

void FeedbackDialog::updateRefine() {
  if (m_refine == nullptr) {
    return;
  }
  const bool wish = cloudKind(kind()) == QLatin1String("wish");
  // The agent looked for once, the first time the kind is Tweak or Feature
  // (not for a bug report); its answer comes back through aiStateChanged.
  if (wish && !m_aiLookedFor && m_ai.lookFor) {
    m_aiLookedFor = true;
    m_ai.lookFor();
  }
  const bool shown = wish && m_ai.ready && m_ai.ask && m_ai.ready();
  if (m_refine->isHidden() != shown) {
    return;
  }
  m_refine->setVisible(shown);
  qInfo().noquote() << QStringLiteral("Feedback: Refine with AI %1")
                           .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (shown) {
    TestSync::singleShot(100, m_refine, [this] {
      logPlace(QStringLiteral("Feedback Refine with AI"), m_refine, m_refine->rect());
    });
  }
}

void FeedbackDialog::refineWithAi() {
  if (!m_ai.ask || cloudKind(kind()) != QLatin1String("wish")) {
    return;
  }
  // The form as it is (mitcad#2626): the texts typed so far, whether the
  // screenshot goes with it, the open design's name and the similar
  // reports shown; the task points the agent at the guide.
  feedback_refine::FormState state;
  state.summary = m_summary->text();
  state.description = m_description->toPlainText();
  state.design = m_ai.design;
  state.cloud = m_toCloud && static_cast<bool>(m_cloud.similar);
  for (const QPair<QString, int>& similar : std::as_const(m_similarShown)) {
    state.similar.append(feedback_refine::Similar{similar.first, similar.second});
  }
  QByteArray screenshot;
  if (m_screenshot->isChecked()) {
    const QImage image = m_view->image();
    QBuffer buffer(&screenshot);
    if (image.isNull() || !buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
      screenshot.clear();
    }
  }
  state.screenshot = !screenshot.isEmpty();
  const feedback_refine::Message message = feedback_refine::message(state);
  qInfo().noquote() << QStringLiteral("Feedback: Refine with AI pressed (screenshot %1, %2 similar reports)")
                           .arg(state.screenshot ? QStringLiteral("attached") : QStringLiteral("none"))
                           .arg(state.similar.size());
  m_ai.ask(message.text, message.context, screenshot);
}

void FeedbackDialog::fieldChanged() {
  if (!m_note.changed()) {
    return;
  }
  m_refineNote->hide();
  qInfo().noquote() << QStringLiteral("Feedback: AI note gone after an edit");
  fitForm();
}

QJsonObject FeedbackDialog::refine(const QJsonObject& arguments, QString* error) {
  // A tweak and a feature are refined as a wish (cloudKind, mitcad#2563).
  const feedback_refine::Fill filled =
      feedback_refine::fill(arguments, cloudKind(kind()), m_description->toPlainText());
  if (!filled.error.isEmpty()) {
    *error = filled.error;
    qInfo().noquote() << QStringLiteral("Feedback: AI refinement refused: %1").arg(logname::text(filled.error));
    return {};
  }
  // The summary and the description; neither change is the user's edit.
  m_note.fillStarted();
  m_summary->setText(filled.summary);
  m_description->setPlainText(filled.description);
  m_note.fillDone();
  m_aiRefined = true;
  m_refineNote->show();
  fitForm();
  qInfo().noquote() << feedback_refine::filledLine(filled);
  return filled.result();
}

void FeedbackDialog::setUpCloud(const QString& account) {
  // Another identity than the form's (mitcad#3295): what was asked for the
  // one before (the kinds open to it, the similar reports) is asked again.
  const bool another = !m_toCloud || account != m_whom;
  m_toCloud = true;
  m_whom = account;
  if (account.isEmpty() || account != m_kindsAccount) {
    // Every kind open until the service says otherwise for this account.
    for (ChoiceTile* tile : std::as_const(m_kindTiles)) {
      tile->setEnabled(true);
    }
  }
  showAudience();
  // The kinds open to the user now (mitcad#2725): asked once per account,
  // with an account only (without one nothing is asked before the first
  // Send).
  if (m_cloud.reportKinds && !account.isEmpty() && account != m_kindsAccount) {
    m_kindsAccount = account;
    QPointer<FeedbackDialog> self(this);
    m_cloud.reportKinds([self, account](const QJsonObject& open) {
      // Only the answer for the account the form still sends as.
      if (!self.isNull() && self->m_whom == account) {
        self->showKinds(open);
      }
    });
  }
  m_addFiles->setVisible(true);
  m_filesBox->setVisible(true);
  showFiles();
  // Similar reports of the summary, with Me Too (the service's public
  // issues and the user's organisation's).
  if (m_cloud.similar && m_similarTimer == nullptr) {
    m_similarTimer = new QTimer(this);
    m_similarTimer->setSingleShot(true);
    m_similarTimer->setInterval(700);
    connect(m_similarTimer, &QTimer::timeout, this, &FeedbackDialog::findSimilar);
    connect(m_summary, &QLineEdit::textChanged, m_similarTimer, qOverload<>(&QTimer::start));
  }
  if (another && m_similarTimer != nullptr) {
    // The summary typed before: its similar reports as this identity sees
    // them.
    if (!m_similar->isHidden()) {
      showSimilar(QJsonArray());
    }
    m_similarAsked.clear();
    if (!m_summary->text().trimmed().isEmpty()) {
      m_similarTimer->start();
    }
  }
  showRoute();
  fitForm();
}

void FeedbackDialog::setUpTracker() {
  m_toCloud = false;
  m_whom.clear();
  m_kindsAccount.clear();
  showAudience();
  // The files added stay in the draft, hidden, and go with it only to
  // MitCad Cloud (feedback()); Paste Image stays (mitcad#4354).
  m_addFiles->setVisible(false);
  m_filesBox->setVisible(false);
  if (m_similarTimer != nullptr) {
    m_similarTimer->stop();
  }
  if (!m_similar->isHidden()) {
    showSimilar(QJsonArray());
  }
  m_similarAsked.clear();
  showRoute();
  fitForm();
}

void FeedbackDialog::showAudience() {
  if (m_toCloud) {
    setWindowTitle(tr("Send Feedback to MitCad Cloud"));
    m_subtitle->setText(tr("You choose who sees each part, and see everything before it is sent."));
    m_contact->setPlaceholderText(tr("Optional; only MitCad's team sees it"));
    m_contact->setToolTip(
        tr("An e-mail address or name for questions about the report; only MitCad's team sees it"));
    m_design->setLine(tr("Private: only MitCad's team"));
    m_design->setToolTip(m_designOpen ? tr("A zip of the design and the files it refers to, private unless you "
                                           "choose otherwise")
                                      : tr("Open a design to include it"));
    m_logs->setToolTip(tr("MitCad's log files; they may name files and designs, so they are private unless you "
                          "choose otherwise"));
  } else {
    setWindowTitle(tr("Send Feedback"));
    m_subtitle->setText(tr("You see everything the report holds before anything is sent."));
    m_contact->setPlaceholderText(tr("Optional; the report is public"));
    m_contact->setToolTip(tr("An e-mail address or name for questions about the report; the report is public"));
    m_design->setLine(tr("A zip with its linked files"));
    m_design->setToolTip(m_designOpen ? tr("A zip of the design, the files it refers to, the report and the "
                                           "screenshot, to attach or e-mail")
                                      : tr("Open a design to include it"));
    m_logs->setToolTip(tr("MitCad's log files, to attach to the issue; they may contain file and design names"));
  }
  // With MitCad Cloud more to show: the kinds in one row each, the toggles
  // without their lines but the design's, which says who sees it. A kind's
  // line becomes its tooltip (a kind closed to the account keeps
  // showKinds' reason); to the issue list every kind is open.
  for (ChoiceTile* tile : std::as_const(m_kindTiles)) {
    tile->setCompact(m_toCloud);
    if (!m_toCloud) {
      tile->setEnabled(true);
      tile->setToolTip(QString());
    } else if (tile->isEnabled()) {
      tile->setToolTip(tile->line());
    }
  }
  const bool region = m_start == FeedbackStart::Region;
  m_diagnostics->setLine(m_toCloud ? QString() : tr("Version, system, graphics"));
  m_screenshot->setLine(m_toCloud  ? QString()
                        : m_pasted ? tr("The pasted picture; drag on it to crop")
                        : region   ? tr("The region; drag on it to crop")
                                   : tr("Drag on it to crop"));
  m_logs->setLine(m_toCloud ? QString() : tr("This session and the last"));
  // The imported file (mitcad#4670): private as the design on either
  // route; a file no longer there says why it cannot go. To MitCad Cloud an
  // assembly goes with the files its import read (mitcad#7096).
  const bool several = m_toCloud && m_importedThere && !m_importedFile.files.isEmpty();
  m_imported->setText(several ? tr("The i&mported files") : tr("The i&mported file"));
  if (several) {
    m_imported->setLine(importedFilesText(m_importedNow));
    m_imported->setToolTip(tr("The assembly and the files its import read, in one zip, private: only MitCad's team"));
  } else if (!m_importedThere) {
    m_imported->setLine(tr("Not found"));
    m_imported->setToolTip(tr("The file the design was imported from is no longer where it was"));
  } else if (m_toCloud) {
    m_imported->setLine(tr("Private: only MitCad's team"));
    m_imported->setToolTip(tr("The file the design was imported from, as it is, private"));
  } else if (!m_importedFile.files.isEmpty()) {
    m_imported->setLine(tr("The file the design came from"));
    m_imported->setToolTip(tr("The assembly file alone. Through MitCad Cloud the files it uses go with it"));
  } else {
    m_imported->setLine(tr("The file the design came from"));
    m_imported->setToolTip(tr("The file the design was imported from, in the design's zip or beside it"));
  }
}

void FeedbackDialog::setImportedFile(const ImportedFile& imported) {
  m_importedFile = imported;
  if (imported.path.isEmpty()) {
    m_importedThere = false;
    m_imported->setChecked(false);
    m_imported->setEnabled(false);
    m_imported->setVisible(false);
    return;
  }
  m_importedThere = QFileInfo(imported.path).isFile();
  if (!imported.files.isEmpty()) {
    m_importedNow = importedFilesNow(imported);
    qInfo().noquote() << QStringLiteral("Feedback imported files: %1 files, %2 bytes, %3 left out")
                             .arg(m_importedNow.files)
                             .arg(m_importedNow.bytes)
                             .arg(m_importedNow.leftOut);
  }
  m_imported->setVisible(true);
  m_imported->setEnabled(m_importedThere);
  // An import with errors (owner's decision): the design and the file it
  // came from on, else both off as the design is.
  const bool on = imported.errors && m_importedThere;
  m_imported->setChecked(on);
  if (imported.errors && m_design->isEnabled()) {
    m_design->setChecked(true);
  }
  // The file by its kind only: its name is the user's.
  qInfo().noquote() << QStringLiteral("Feedback imported file: .%1 file, %2%3, design %4")
                           .arg(QFileInfo(imported.path).suffix().toLower(),
                                !m_importedThere ? QStringLiteral("not there")
                                : on             ? QStringLiteral("on")
                                                 : QStringLiteral("off"),
                                imported.errors ? QStringLiteral(", the import had errors") : QString(),
                                m_design->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  showAudience();
  fitForm();
}

void FeedbackDialog::setCloud(FeedbackCloud cloud) {
  const QString before = routeWords();
  m_cloud = std::move(cloud);
  if (!m_cloud.account.isEmpty()) {
    setUpCloud(m_cloud.account);
  } else if (m_cloud.withoutAccountChosen) {
    // Signed out after Send Without an Account was chosen: without one again.
    setUpCloud(QString());
  } else if (m_toCloud) {
    setUpTracker();
  } else {
    // The same route: the strip again with what MitCad Cloud offers now
    // (Sign In… again after a sign-in that did not finish).
    showRoute();
    fitForm();
  }
  const QString now = routeWords();
  if (now == before) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Feedback: the form keeps its draft: %1 -> %2").arg(before, now);
  if (!m_whom.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Feedback: to MitCad Cloud as %1").arg(m_whom);
  }
}

QString FeedbackDialog::routeWords() const {
  if (!m_toCloud) {
    return QStringLiteral("the public issue list");
  }
  return m_whom.isEmpty() ? QStringLiteral("MitCad Cloud without an account")
                          : QStringLiteral("MitCad Cloud as %1").arg(m_whom);
}

void FeedbackDialog::showRoute() {
  auto* layout = qobject_cast<QHBoxLayout*>(m_route->layout());
  clearLayout(layout);
  auto* icon = new QLabel(m_route);
  icon->setPixmap(themeIcon(m_toCloud ? QStringLiteral("cloud") : QStringLiteral("globe")).pixmap(uiIconSize(18, 18)));
  layout->addWidget(icon, 0, Qt::AlignTop);
  auto* column = new QVBoxLayout;
  column->setSpacing(4);
  auto* text = new QLabel(m_route);
  text->setObjectName(QStringLiteral("feedbackRouteText"));
  text->setWordWrap(true);
  column->addWidget(text);
  layout->addLayout(column, 1);
  if (m_toCloud) {
    // To MitCad Cloud: as whom, and My Reports.
    text->setTextFormat(Qt::RichText);
    text->setText(m_whom.isEmpty() ? tr("To MitCad Cloud without an account")
                                   : tr("To MitCad Cloud as <b>%1</b>").arg(m_whom.toHtmlEscaped()));
    if (m_cloud.myReports) {
      auto* reports = new LinkButton(tr("My &Reports"), m_route);
      reports->setObjectName(QStringLiteral("feedbackMyReports"));
      reports->setToolTip(tr("The reports you sent to MitCad Cloud, their status and the replies"));
      connect(reports, &QAbstractButton::clicked, this, [this] {
        qInfo().noquote() << QStringLiteral("Feedback: My Reports");
        m_cloud.myReports();
      });
      layout->addWidget(reports, 0, Qt::AlignVCenter);
    }
    return;
  }
  // The public issue list in the browser; Sign In… and Send Without an
  // Account when MitCad Cloud can take the report (and, while it is off,
  // turn it on with its terms accepted: the one-time connection).
  text->setTextFormat(Qt::PlainText);
  if (!m_cloud.available) {
    // MitCad Cloud not available (mitcad#2988): nothing of it named.
    text->setText(tr("Goes to the public issue list in your browser."));
    return;
  }
  text->setText(tr("Goes to the public issue list in your browser. With MitCad Cloud it goes directly, files "
                   "included."));
  if (!m_cloud.signIn && !m_cloud.withoutAccount) {
    return;
  }
  if (m_cloud.turnsOn) {
    const QString terms = m_cloud.termsUrl.isEmpty()
                              ? tr("Either one turns on MitCad Cloud and accepts its Terms of Service.")
                              : tr("Either one turns on MitCad Cloud and accepts its <a href=\"%1\">Terms of "
                                   "Service</a>.")
                                    .arg(m_cloud.termsUrl.toHtmlEscaped());
    auto* termsLabel = dimLabel(terms, 0.85, m_route);
    termsLabel->setObjectName(QStringLiteral("feedbackTerms"));
    termsLabel->setTextFormat(Qt::RichText);
    termsLabel->setOpenExternalLinks(false);
    termsLabel->setTextInteractionFlags(Qt::LinksAccessibleByMouse | Qt::LinksAccessibleByKeyboard);
    connect(termsLabel, &QLabel::linkActivated, this, [this](const QString& link) {
      qInfo().noquote() << QStringLiteral("Feedback: the Terms of Service");
      if (m_cloud.openLink) {
        m_cloud.openLink(QUrl(link));
      }
    });
    column->addWidget(termsLabel);
  }
  auto* choices = new QHBoxLayout;
  choices->setSpacing(8);
  choices->addStretch(1);
  QPushButton* signIn = nullptr;
  if (m_cloud.signIn) {
    signIn = new QPushButton(tr("Sign &In…"), m_route);
    signIn->setObjectName(QStringLiteral("feedbackSignIn"));
    signIn->setAutoDefault(false);
    signIn->setToolTip(tr("Sign in to MitCad Cloud in your browser"));
    choices->addWidget(signIn);
    connect(signIn, &QPushButton::clicked, this, [this, text, signIn] {
      qInfo().noquote() << QStringLiteral("Feedback: Sign In");
      // The form stays open with its draft (mitcad#3295): once signed in it
      // goes to MitCad Cloud as the account (setCloud), with nothing sent
      // before Preview and Send.
      text->setText(tr("Sign in to MitCad Cloud in your browser; what you wrote stays in this form."));
      signIn->setEnabled(false);
      // A copy: the sign-in's end gives the form its new route (setCloud),
      // which replaces m_cloud and this strip.
      const std::function<void()> signInNow = m_cloud.signIn;
      QPointer<FeedbackDialog> self(this);
      signInNow();
      if (self.isNull() || m_toCloud) {
        return;
      }
      // Not signed in (cancelled, or it failed): the strip as it was, Sign
      // In… again.
      qInfo().noquote() << QStringLiteral("Feedback: the sign-in did not finish; the form keeps its draft");
      showRoute();
      fitForm();
    });
  }
  QPushButton* without = nullptr;
  if (m_cloud.withoutAccount) {
    without = new QPushButton(tr("Send Without an &Account"), m_route);
    without->setObjectName(QStringLiteral("feedbackWithoutAccount"));
    without->setAutoDefault(false);
    without->setToolTip(tr("Send this report to MitCad Cloud from this computer, without signing in or giving an "
                           "e-mail address"));
    choices->addWidget(without);
    connect(without, &QPushButton::clicked, this, [this] {
      qInfo().noquote() << QStringLiteral("Feedback: Send Without an Account");
      m_cloud.withoutAccount();
      setUpCloud(QString());
      qInfo().noquote() << QStringLiteral("Feedback: to MitCad Cloud without an account");
      m_summary->setFocus();
    });
  }
  column->addLayout(choices);
  TestSync::singleShot(100, this, [signIn = QPointer<QPushButton>(signIn), without = QPointer<QPushButton>(without)] {
    if (!signIn.isNull()) {
      logPlace(QStringLiteral("Feedback Sign In"), signIn, signIn->rect());
    }
    if (!without.isNull()) {
      logPlace(QStringLiteral("Feedback Send Without an Account"), without, without->rect());
    }
  });
}

void FeedbackDialog::setScreenshot(const QImage& screenshot, bool empty) {
  // The window's or the region's picture: a pasted one's texts go
  // (pasteImage sets them again after this).
  if (m_pasted) {
    const bool region = m_start == FeedbackStart::Region;
    m_pasted = false;
    m_reset->setText(region ? tr("Whol&e Region") : tr("Whol&e Window"));
    m_screenshot->setToolTip(region ? tr("A screenshot of the region you dragged over; drag over the part to keep")
                                    : tr("A screenshot of the window; drag over the part to keep"));
    showAudience();
  }
  m_view->setImage(screenshot);
  m_screenshot->setEnabled(!screenshot.isNull());
  m_screenshot->setChecked(!screenshot.isNull() && !empty);
  m_emptyRow->setVisible(empty && m_start == FeedbackStart::Region);
  fitForm();
  if (empty) {
    qInfo().noquote() << QStringLiteral("Feedback screenshot came out empty: not attached, Try Again offered");
  } else {
    qInfo().noquote() << QStringLiteral("Feedback screenshot %1x%2").arg(screenshot.width()).arg(screenshot.height());
  }
}

void FeedbackDialog::updatePaste() {
  if (m_paste == nullptr) {
    return;
  }
  const bool image = clipboardHasImage();
  qInfo().noquote() << (image ? QStringLiteral("Feedback: Paste Image enabled")
                              : QStringLiteral("Feedback: Paste Image disabled: no picture on the clipboard"));
  m_paste->setEnabled(image);
  m_paste->setToolTip(image ? tr("Use the picture on the clipboard as the screenshot, in place of the one taken")
                            : tr("The clipboard holds no picture: copy one first, for example with the system's "
                                 "screenshot tool"));
}

void FeedbackDialog::pasteImage(const QString& how) {
  const QImage image = clipboardImage();
  if (image.isNull()) {
    qInfo().noquote() << QStringLiteral("Feedback: no picture on the clipboard to paste (%1)").arg(how);
    updatePaste();
    return;
  }
  // The pasted picture replaces the window's or the region's; the crop is
  // undone, and Whole Picture undoes a crop of it.
  qInfo().noquote() << QStringLiteral("Feedback: picture pasted from the clipboard (%1x%2, %3)")
                           .arg(image.width())
                           .arg(image.height())
                           .arg(how);
  setScreenshot(image, false);
  m_pasted = true;
  m_reset->setText(tr("Whol&e Picture"));
  m_screenshot->setToolTip(tr("The picture you pasted; drag over the part to keep"));
  showAudience();
  // The pasted picture in sight: in a form that scrolls to fit a low screen
  // (1024x768), the crop view under the tiles is below the rows in sight,
  // and a paste would change nothing the user sees. Its place logged again
  // (Screenshot already on logs none of its own).
  TestSync::singleShot(0, this, [this] {
    if (!m_viewRow->isVisible()) {
      return;
    }
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    m_scroll->ensureWidgetVisible(m_view, 0, 0);
    m_view->logPlace(QStringLiteral("Feedback screenshot"));
  });
}

Feedback FeedbackDialog::feedback() const {
  Feedback feedback;
  const QAbstractButton* chosen = m_kinds->checkedButton();
  feedback.kind = chosen != nullptr ? chosen->property("feedbackKind").toString() : QStringLiteral("bug");
  feedback.summary = m_summary->text().trimmed();
  feedback.description = m_description->toPlainText().trimmed();
  feedback.contact = m_contact->text().trimmed();
  feedback.diagnostics = m_diagnostics->isChecked();
  if (m_screenshot->isChecked()) {
    feedback.screenshot = m_view->image();
  }
  feedback.includeDesign = m_design->isEnabled() && m_design->isChecked();
  feedback.includeImported = !m_imported->isHidden() && m_imported->isEnabled() && m_imported->isChecked();
  feedback.includeLogs = m_logs->isChecked();
  // The files added go only to MitCad Cloud (the issue list takes none);
  // to the issue list they stay in the draft for a later sign-in.
  feedback.files = m_toCloud ? m_files : QStringList();
  feedback.aiRefined = m_aiRefined;
  feedback.screenshotPrivate = m_start == FeedbackStart::Region;
  return feedback;
}

void FeedbackDialog::pickFiles() { addFiles(dialogOpenFileNames(this, tr("Add Files to the Report"))); }

void FeedbackDialog::addFiles(const QStringList& picked) {
  for (const QString& file : picked) {
    if (!m_files.contains(file)) {
      m_files << file;
    }
  }
  qInfo().noquote() << QStringLiteral("Feedback files: %1").arg(m_files.size());
  showFiles();
}

void FeedbackDialog::showFiles() {
  showFileChips(m_filesBox, m_files, [this](const QString& file) {
    m_files.removeAll(file);
    qInfo().noquote() << QStringLiteral("Feedback files: %1").arg(m_files.size());
    showFiles();
  });
}

void showFileChips(QWidget* box, const QStringList& files, const std::function<void(const QString& file)>& remove) {
  auto* chips = qobject_cast<QGridLayout*>(box->layout());
  clearLayout(chips);
  // Each file a chip with its name and a small × that removes it.
  int index = 0;
  for (const QString& file : files) {
    const QString name = QFileInfo(file).fileName();
    auto* chip = new FormBox(FormBox::Look::Fill, box);
    chip->setObjectName(QStringLiteral("feedbackFile"));
    chip->setToolTip(QDir::toNativeSeparators(file));
    auto* chipLayout = new QHBoxLayout(chip);
    chipLayout->setContentsMargins(8, 0, 0, 0);
    chipLayout->setSpacing(4);
    auto* label = new QLabel(chip);
    label->setTextFormat(Qt::PlainText);
    label->setText(label->fontMetrics().elidedText(name, Qt::ElideMiddle, 180));
    chipLayout->addWidget(label, 1);
    auto* cross = new QToolButton(chip);
    cross->setObjectName(QStringLiteral("feedbackRemoveFile"));
    setFlatCardButton(cross);
    cross->setIcon(themeIcon(QStringLiteral("dismiss")));
    cross->setIconSize(uiIconSize(14, 14));
    cross->setToolTip(FeedbackDialog::tr("Remove %1 from the report").arg(name));
    cross->setAccessibleName(FeedbackDialog::tr("Remove %1").arg(name));
    chipLayout->addWidget(cross);
    // Copies: the chip goes with the list it was made of.
    QObject::connect(cross, &QToolButton::clicked, box, [remove, file] { remove(file); });
    chips->addWidget(chip, index / 2, index % 2);
    ++index;
  }
}

void FeedbackDialog::findSimilar() {
  const QString query = m_summary->text().trimmed();
  if (query.size() < 4 || query == m_similarAsked || !m_cloud.similar) {
    return;
  }
  m_similarAsked = query;
  QPointer<FeedbackDialog> self(this);
  m_cloud.similar(query, [self, query](const QJsonArray& items) {
    // Only the answer to the summary as it still is.
    if (self.isNull() || self->m_summary->text().trimmed() != query) {
      return;
    }
    self->showSimilar(items);
  });
}

void FeedbackDialog::showSimilar(const QJsonArray& items) {
  while (QLayoutItem* item = m_similarLayout->takeAt(0)) {
    if (item->widget() != nullptr) {
      item->widget()->deleteLater();
    }
    delete item;
  }
  QStringList titles;
  m_similarShown.clear();
  int shown = 0;
  for (const QJsonValue& value : items) {
    if (shown == 3) {
      break;
    }
    const QJsonObject issue = value.toObject();
    const QString id = issue.value(QStringLiteral("id")).toString();
    const QString title = issue.value(QStringLiteral("title")).toString();
    if (id.isEmpty() || title.isEmpty()) {
      continue;
    }
    ++shown;
    titles << title;
    auto* row = new QWidget(m_similar);
    m_similarShown.append(qMakePair(title, issue.value(QStringLiteral("votes")).toInt()));
    auto* rowLayout = new QHBoxLayout(row);
    rowLayout->setContentsMargins(0, 0, 0, 0);
    const int votes = issue.value(QStringLiteral("votes")).toInt();
    // While it gathers votes before review (mitcad-cloud#85): how many more.
    const int needed = issue.value(QStringLiteral("votes_needed")).toInt();
    // The vote limit: Me Too still adds the diagnostics and follows the
    // report, without the vote.
    const bool canVote = issue.value(QStringLiteral("can_vote")).toBool(true);
    auto* label = new QLabel(row);
    label->setTextFormat(Qt::PlainText);
    QString text = tr("%1 · %n vote(s)", nullptr, votes).arg(title);
    if (needed > 0) {
      text += QStringLiteral(" · ") + tr("Needs %n more vote(s) before review", nullptr, needed);
    }
    label->setText(text);
    label->setWordWrap(true);
    rowLayout->addWidget(label, 1);
    auto* meToo = new QPushButton(tr("Me Too"), row);
    meToo->setObjectName(QStringLiteral("feedbackMeToo"));
    meToo->setAutoDefault(false);
    meToo->setToolTip(canVote ? tr("Adds your vote and masked diagnostics to that report privately; tells you when "
                                   "it changes")
                              : tr("Adds your masked diagnostics privately and tells you when it changes; voting "
                                   "needs more karma"));
    meToo->setEnabled(static_cast<bool>(m_cloud.meToo));
    if (needed > 0 || !canVote) {
      qInfo().noquote() << QStringLiteral("Feedback similar votes: %1: %2 more needed, %3")
                               .arg(title)
                               .arg(needed)
                               .arg(canVote ? QStringLiteral("can vote")
                                            : QStringLiteral("vote blocked (%1)")
                                                  .arg(issue.value(QStringLiteral("vote_blocked")).toString()));
    }
    rowLayout->addWidget(meToo, 0, Qt::AlignTop);
    connect(meToo, &QPushButton::clicked, this, [this, meToo, id, title] {
      meToo->setEnabled(false);
      qInfo().noquote() << QStringLiteral("Feedback Me Too: %1").arg(title);
      QPointer<QPushButton> button(meToo);
      m_cloud.meToo(id, [button, title](bool ok) {
        qInfo().noquote() << QStringLiteral("Feedback Me Too %1: %2").arg(ok ? QStringLiteral("taken") : QStringLiteral("failed"), title);
        if (!button.isNull()) {
          button->setText(ok ? tr("Added") : tr("Me Too"));
          button->setEnabled(!ok);
        }
      });
    });
    m_similarLayout->addWidget(row);
    TestSync::singleShot(100, meToo, [meToo, title] {
      logPlace(QStringLiteral("Feedback similar Me Too %1").arg(title), meToo, meToo->rect());
    });
  }
  m_similar->setVisible(shown > 0);
  fitForm();
  qInfo().noquote() << QStringLiteral("Feedback similar: %1%2").arg(shown).arg(
      titles.isEmpty() ? QString() : QStringLiteral(": ") + titles.join(QStringLiteral("; ")));
}

void FeedbackDialog::showKinds(const QJsonObject& open) {
  QStringList closed;
  for (ChoiceTile* tile : std::as_const(m_kindTiles)) {
    const QString kind = tile->property("feedbackKind").toString();
    // A kind the answer does not name is open: the service decides at Send.
    // Tweak and Feature are the service's wish (cloudKind, mitcad#2563).
    const bool isOpen = open.value(cloudKind(kind)).toBool(true);
    tile->setEnabled(isOpen);
    tile->setToolTip(isOpen ? tile->line() : tr("Not open to you yet: it needs more karma from your earlier reports"));
    if (!isOpen) {
      closed << kind;
    }
  }
  // The choice moved off a closed kind, to the first open one.
  const QAbstractButton* chosen = m_kinds->checkedButton();
  if (chosen != nullptr && !chosen->isEnabled()) {
    for (ChoiceTile* tile : std::as_const(m_kindTiles)) {
      if (tile->isEnabled()) {
        tile->setChecked(true);
        break;
      }
    }
  }
  qInfo().noquote() << (closed.isEmpty() ? QStringLiteral("Feedback kinds: all open")
                                         : QStringLiteral("Feedback kinds: not open: %1")
                                               .arg(closed.join(QStringLiteral(", "))));
}

void FeedbackDialog::done(int result) {
  if (m_previewing) {
    m_closedInPreview = true;
  }
  // Nothing to say any more: the mark's delay does not run out later.
  setWaiting(false);
  QDialog::done(result);
}

void FeedbackDialog::setWaiting(bool on) { m_waiting->setBusy(on ? m_waitingText->text() : QString()); }

void FeedbackDialog::preview() {
  if (m_previewing) {
    // A second one inside the first would send the report and delete the
    // form, and the first would go on with the deleted form (mitcad#7095).
    qInfo().noquote() << QStringLiteral("Send Feedback: the preview is under way already");
    return;
  }
  const Feedback form = feedback();
  qInfo().noquote() << QStringLiteral("Feedback form: kind %1, summary '%2', description %3 characters, contact %4, "
                                      "diagnostics %5, screenshot %6, design %7, logs %8")
                           .arg(form.kind, form.summary)
                           .arg(form.description.size())
                           .arg(form.contact.isEmpty() ? QStringLiteral("none") : QStringLiteral("given"),
                                form.diagnostics ? QStringLiteral("on") : QStringLiteral("off"),
                                form.screenshot.isNull() ? QStringLiteral("none")
                                                         : QStringLiteral("%1x%2")
                                                               .arg(form.screenshot.width())
                                                               .arg(form.screenshot.height()),
                                form.includeDesign ? QStringLiteral("on") : QStringLiteral("off"),
                                form.includeLogs ? QStringLiteral("on") : QStringLiteral("off"))
                    + (form.screenshotPrivate ? QStringLiteral(", screenshot private") : QString());
  // The form stays until the preview has returned, however it closes; only
  // its window's end deletes it before that (ReportCenter::leaveWaiting).
  const QPointer<FeedbackDialog> self(this);
  const std::function<bool(const Feedback&)> show = m_preview;
  const bool deletes = testAttribute(Qt::WA_DeleteOnClose);
  setAttribute(Qt::WA_DeleteOnClose, false);
  m_previewing = true;
  m_closedInPreview = false;
  const bool focused = m_previewButton->hasFocus();
  m_previewButton->setEnabled(false);
  // Why it is dimmed (mitcad#7148).
  const QString usualTip = m_previewButton->toolTip();
  m_previewButton->setToolTip(tr("This report's preview is under way; there is one at a time"));
  const bool sent = show(form);
  if (self.isNull()) {
    return;
  }
  m_previewing = false;
  setAttribute(Qt::WA_DeleteOnClose, deletes);
  if (m_closedInPreview) {
    if (deletes) {
      deleteLater();
    }
    return;
  }
  m_previewButton->setEnabled(true);
  m_previewButton->setToolTip(usualTip);
  if (focused) {
    m_previewButton->setFocus();
  }
  if (sent) {
    accept();
  }
}

// ---------------------------------------------------------------------------
// The preview

ReportPreviewDialog::ReportPreviewDialog(const Report& report, const QImage& screenshot, const QString& destination,
                                         QWidget* parent, const QString& logFile, const DesignZip& design,
                                         const QStringList& sessionLogs, const CloudPreview& cloud,
                                         const QString& importedFile)
    : QDialog(parent), m_report(report), m_screenshot(screenshot), m_logFile(logFile), m_design(design),
      m_sessionLogs(sessionLogs), m_importedFile(importedFile), m_cloud(cloud) {
  // MitCad Cloud (mitcad#1961): who sees each group of parts, preselected
  // by the policy.
  const bool toCloud = cloudRoute();
  for (const QString& group : {QStringLiteral("text"), QStringLiteral("diagnostics"), QStringLiteral("screenshot"),
                               QStringLiteral("logs"), QStringLiteral("design"), QStringLiteral("files")}) {
    const bool open = group == QLatin1String("text") || group == QLatin1String("diagnostics");
    m_public.insert(group, !m_cloud.forcedPrivate && m_cloud.publicByDefault.value(group, open));
  }
  // The design's zip is always private (owner 18.11.2026).
  m_public.insert(QStringLiteral("design"), false);
  setObjectName(QStringLiteral("reportPreview"));
  setWindowTitle(tr("Review Report"));
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("This is everything the report contains. Edit any part, or uncheck what should "
                              "not be sent. Folders, your user name and the computer's name are masked."),
                           this);
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* titleRow = new QFormLayout;
  m_title = new QLineEdit(report.title, this);
  m_title->setObjectName(QStringLiteral("reportTitle"));
  titleRow->addRow(tr("&Title:"), m_title);
  layout->addLayout(titleRow);

  auto* scroll = new QScrollArea(this);
  scroll->setObjectName(QStringLiteral("reportSections"));
  scroll->setWidgetResizable(true);
  auto* content = new QWidget(scroll);
  auto* sections = new QVBoxLayout(content);
  for (const Section& section : report.sections) {
    auto* box = new QGroupBox(section.title, content);
    box->setObjectName(QStringLiteral("reportSection_") + section.id);
    box->setCheckable(true);
    box->setChecked(section.included);
    mac::styleSection(box);
    auto* boxLayout = new QVBoxLayout(box);
    QPlainTextEdit* text = textEdit(section.text, section.code, box);
    text->setObjectName(QStringLiteral("reportText_") + section.id);
    if (section.id == QStringLiteral("description") && section.text.isEmpty()) {
      text->setPlaceholderText(tr("What were you doing when it happened? (optional)"));
    }
    boxLayout->addWidget(text);
    if (toCloud) {
      addVisibility(box, visibilityGroup(section.id));
    }
    connect(box, &QGroupBox::toggled, this, [id = section.id](bool on) {
      qInfo().noquote() << QStringLiteral("Report section %1 %2").arg(id, on ? QStringLiteral("included")
                                                                                : QStringLiteral("left out"));
    });
    sections->addWidget(box);
    m_boxes << box;
    m_texts << text;
  }
  if (!screenshot.isNull()) {
    m_screenshotBox = new QGroupBox(toCloud ? tr("Screenshot") : tr("Screenshot (attached by you in the issue form)"),
                                    content);
    m_screenshotBox->setObjectName(QStringLiteral("reportSection_screenshot"));
    m_screenshotBox->setCheckable(true);
    m_screenshotBox->setChecked(true);
    mac::styleSection(m_screenshotBox);
    auto* boxLayout = new QVBoxLayout(m_screenshotBox);
    auto* image = new QLabel(m_screenshotBox);
    image->setPixmap(QPixmap::fromImage(screenshot.scaled(QSize(400, 250), Qt::KeepAspectRatio,
                                                          Qt::SmoothTransformation)));
    boxLayout->addWidget(image);
    // A screenshot larger than the report takes (a big picture pasted,
    // mitcad#4354): said here, as the design's zip is.
    const qint64 limit = sizeLimit();
    const qint64 bytes = screenshotBytesOver(screenshot, limit);
    if (bytes > limit) {
      auto* large = new QLabel(
          toCloud ? tr("The screenshot is %1, larger than the %2 a report takes: crop it in the form or leave it out.")
                        .arg(designZipSizeText(bytes), designZipSizeText(limit))
                  : tr("The screenshot is %1, larger than the %2 an issue takes: crop it in the form or leave it "
                       "out.")
                        .arg(designZipSizeText(bytes), designZipSizeText(limit)),
          m_screenshotBox);
      large->setObjectName(QStringLiteral("reportScreenshotTooLarge"));
      large->setWordWrap(true);
      boxLayout->addWidget(large);
      qInfo().noquote()
          << QStringLiteral("Report screenshot over the limit: %1 bytes, the limit %2").arg(bytes).arg(limit);
    }
    if (toCloud) {
      addVisibility(m_screenshotBox, QStringLiteral("screenshot"));
    } else {
      auto* note = new QLabel(tr("An issue form opened from a link cannot take files: Send saves the screenshot "
                                 "and tells you where, to drag it into the form."),
                              m_screenshotBox);
      note->setWordWrap(true);
      boxLayout->addWidget(note);
    }
    connect(m_screenshotBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section screenshot %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_screenshotBox);
  }
  if (!logFile.isEmpty()) {
    // The debug log (mitcad#269): only when the user checks it.
    m_logFileBox =
        new QGroupBox(toCloud ? tr("Debug log") : tr("Debug log (attached by you in the issue form)"), content);
    m_logFileBox->setObjectName(QStringLiteral("reportSection_logfile"));
    m_logFileBox->setCheckable(true);
    m_logFileBox->setChecked(false);
    mac::styleSection(m_logFileBox);
    auto* boxLayout = new QVBoxLayout(m_logFileBox);
    auto* note = new QLabel(
        toCloud ? tr("The latest debug log, %1. It stays on this computer unless you check this. A log may contain "
                     "file paths, design names and entity names.")
                      .arg(QDir::toNativeSeparators(logFile).toHtmlEscaped())
                : tr("The latest debug log, %1. It stays on this computer unless you check this: Send then tells "
                     "you where it is, to drag it into the form. A log may contain file paths, design names and "
                     "entity names.")
                      .arg(QDir::toNativeSeparators(logFile).toHtmlEscaped()),
        m_logFileBox);
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    boxLayout->addWidget(note);
    if (toCloud) {
      addVisibility(m_logFileBox, QStringLiteral("logs"));
    }
    connect(m_logFileBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section logfile %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_logFileBox);
  }
  if (!m_design.path.isEmpty()) {
    // Include the design (mitcad#1795): the zip, made for the preview to
    // show its size; Send makes it again with the report as sent.
    m_designBox = new QGroupBox(toCloud ? tr("Design (a zip of it and the files it refers to)")
                                        : tr("Design (a zip you attach to the issue or e-mail)"),
                                content);
    m_designBox->setObjectName(QStringLiteral("reportSection_design"));
    m_designBox->setCheckable(true);
    m_designBox->setChecked(m_design.error.isEmpty());
    m_designBox->setEnabled(m_design.error.isEmpty());
    mac::styleSection(m_designBox);
    auto* boxLayout = new QVBoxLayout(m_designBox);
    QString text;
    if (!m_design.error.isEmpty()) {
      text = tr("Could not make the design's zip: %1").arg(m_design.error.toHtmlEscaped());
    } else if (toCloud) {
      text = tr("%1, %2. It holds the open design as it is now and the designs and files it refers to. Names in it "
                "are not masked.")
                 .arg(QFileInfo(m_design.path).fileName().toHtmlEscaped(), designZipSizeText(m_design.size));
      if (m_design.size > sizeLimit()) {
        text += QLatin1Char(' ') + tr("It is larger than the %1 a report takes: leave it out.")
                                       .arg(designZipSizeText(sizeLimit()));
      }
    } else {
      text = tr("%1, %2. It holds the open design as it is now, the designs and files it refers to, this report, "
                "the screenshot and the log of this run. Names in it are not masked.")
                 .arg(QFileInfo(m_design.path).fileName().toHtmlEscaped(), designZipSizeText(m_design.size));
      if (m_design.size > sizeLimit()) {
        text += QLatin1Char(' ') + tr("It is larger than the 25 MB an issue takes: e-mail it to %1 and write "
                                      "its name in the issue.")
                                       .arg(QLatin1String(kTestFileAddress));
      }
    }
    auto* note = new QLabel(text, m_designBox);
    note->setObjectName(QStringLiteral("reportDesignNote"));
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    boxLayout->addWidget(note);
    if (toCloud && m_design.error.isEmpty()) {
      addVisibility(m_designBox, QStringLiteral("design"));
    }
    connect(m_designBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section design %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_designBox);
  }
  const bool several = toCloud && !m_cloud.imported.files.isEmpty();
  if (!m_importedFile.isEmpty() && several && QFileInfo(m_importedFile).isFile()) {
    // An imported assembly with the files its import read (mitcad#7096):
    // one zip, made when the report is sent. Its size is not known before,
    // so the limit is checked then.
    const ImportedFilesNow now = importedFilesNow(m_cloud.imported);
    m_importedBox = new QGroupBox(tr("Imported files (the assembly the design came from and the files it uses)"),
                                  content);
    m_importedBox->setObjectName(QStringLiteral("reportSection_imported"));
    m_importedBox->setCheckable(true);
    m_importedBox->setChecked(true);
    mac::styleSection(m_importedBox);
    auto* boxLayout = new QVBoxLayout(m_importedBox);
    QString text = tr("%1: %2, packed when sent. They go in one zip as they are; names in them are not masked. "
                      "The folders above them are not named.")
                       .arg(QFileInfo(m_importedFile).fileName().toHtmlEscaped(), importedFilesText(now));
    if (now.leftOut > 0) {
      text += QLatin1Char(' ') + tr("Files that were not found are left out.");
    }
    auto* note = new QLabel(text, m_importedBox);
    note->setObjectName(QStringLiteral("reportImportedNote"));
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    auto* fixed = new QLabel(tr("Who sees it: Private (always)"), m_importedBox);
    fixed->setObjectName(QStringLiteral("reportVisibility_imported"));
    fixed->setToolTip(tr("The imported files are always private, as the design"));
    boxLayout->addWidget(fixed);
    boxLayout->addWidget(note);
    connect(m_importedBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section imported %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_importedBox);
  } else if (!m_importedFile.isEmpty()) {
    // The imported file (mitcad#4670): the file the design came from, as it
    // is on this computer; private always, as the design.
    const QFileInfo imported(m_importedFile);
    const bool there = imported.isFile();
    const bool inZip = !m_design.path.isEmpty() && m_design.error.isEmpty();
    m_importedBox = new QGroupBox(toCloud ? tr("Imported file (the file the design came from)")
                                          : tr("Imported file (the file the design came from, to attach or e-mail)"),
                                  content);
    m_importedBox->setObjectName(QStringLiteral("reportSection_imported"));
    m_importedBox->setCheckable(true);
    m_importedBox->setChecked(there);
    m_importedBox->setEnabled(there);
    mac::styleSection(m_importedBox);
    auto* boxLayout = new QVBoxLayout(m_importedBox);
    const QString name = imported.fileName().toHtmlEscaped();
    const QString size = designZipSizeText(imported.size());
    QString text;
    if (!there) {
      text = tr("%1 is no longer where the design was imported from, so it cannot go with the report.").arg(name);
    } else if (toCloud) {
      text = tr("%1, %2. It is sent as it is, byte for byte; names in it are not masked.").arg(name, size);
      if (imported.size() > sizeLimit()) {
        text += QLatin1Char(' ') + tr("It is larger than the %1 a report takes: leave it out.")
                                       .arg(designZipSizeText(sizeLimit()));
      }
    } else if (inZip) {
      text = tr("%1, %2. It goes into the design's zip as it is; names in it are not masked.").arg(name, size);
    } else {
      text = tr("%1, %2. Send copies it into a folder and opens it, to attach it to the issue or e-mail it; names "
                "in it are not masked.")
                 .arg(name, size);
      if (imported.size() > sizeLimit()) {
        text += QLatin1Char(' ') + tr("It is larger than the 25 MB an issue takes: e-mail it to %1 and write "
                                      "its name in the issue.")
                                       .arg(QLatin1String(kTestFileAddress));
      }
    }
    auto* note = new QLabel(text, m_importedBox);
    note->setObjectName(QStringLiteral("reportImportedNote"));
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    boxLayout->addWidget(note);
    if (toCloud && there) {
      // Private always, as the design (no choice): it goes in the design's
      // part of the report.
      auto* fixed = new QLabel(tr("Who sees it: Private (always)"), m_importedBox);
      fixed->setObjectName(QStringLiteral("reportVisibility_imported"));
      fixed->setToolTip(tr("The imported file is always private, as the design"));
      boxLayout->insertWidget(0, fixed);
    }
    connect(m_importedBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section imported %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_importedBox);
  }
  if (!m_sessionLogs.isEmpty()) {
    // Include the logs (mitcad#1896): this session's file and the previous
    // session's, as they are on disk.
    m_sessionLogsBox =
        new QGroupBox(toCloud ? tr("Session logs") : tr("Session logs (files you attach to the issue)"), content);
    m_sessionLogsBox->setObjectName(QStringLiteral("reportSection_sessionlogs"));
    m_sessionLogsBox->setCheckable(true);
    m_sessionLogsBox->setChecked(true);
    mac::styleSection(m_sessionLogsBox);
    auto* boxLayout = new QVBoxLayout(m_sessionLogsBox);
    QStringList names;
    for (const QString& log : std::as_const(m_sessionLogs)) {
      names << QStringLiteral("%1 (%2)").arg(QFileInfo(log).fileName().toHtmlEscaped(),
                                             designZipSizeText(QFileInfo(log).size()));
    }
    const QString text =
        (toCloud ? tr("%1.")
                 : m_design.path.isEmpty() || !m_design.error.isEmpty()
                       ? tr("%1. Send copies them into a folder and opens it, to drag them into the form.")
                       : tr("%1. They go into the design's zip."))
            .arg(names.join(QStringLiteral(", "))) +
        QLatin1Char(' ') + tr("A log may contain file paths, design names and entity names; it is not masked.");
    auto* note = new QLabel(text, m_sessionLogsBox);
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    boxLayout->addWidget(note);
    if (toCloud) {
      addVisibility(m_sessionLogsBox, QStringLiteral("logs"));
    }
    connect(m_sessionLogsBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section sessionlogs %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_sessionLogsBox);
  }
  if (toCloud && !m_cloud.files.isEmpty()) {
    // The files the user added in the form.
    m_filesBox = new QGroupBox(tr("Added files"), content);
    m_filesBox->setObjectName(QStringLiteral("reportSection_files"));
    m_filesBox->setCheckable(true);
    m_filesBox->setChecked(true);
    mac::styleSection(m_filesBox);
    auto* boxLayout = new QVBoxLayout(m_filesBox);
    QStringList names;
    for (const QString& file : std::as_const(m_cloud.files)) {
      names << QStringLiteral("%1 (%2)").arg(QFileInfo(file).fileName().toHtmlEscaped(),
                                             designZipSizeText(QFileInfo(file).size()));
    }
    auto* note = new QLabel(tr("%1. Sent as they are, not masked.").arg(names.join(QStringLiteral(", "))), m_filesBox);
    note->setWordWrap(true);
    boxLayout->addWidget(note);
    addVisibility(m_filesBox, QStringLiteral("files"));
    connect(m_filesBox, &QGroupBox::toggled, this, [](bool on) {
      qInfo().noquote() << QStringLiteral("Report section files %1")
                               .arg(on ? QStringLiteral("included") : QStringLiteral("left out"));
    });
    sections->addWidget(m_filesBox);
  }
  sections->addStretch(1);
  scroll->setWidget(content);
  layout->addWidget(scroll, 1);

  if (!report.key.isEmpty()) {
    auto* key = new QLabel(tr("Duplicate key: mitcad-%1 (the same error gives the same key, so that reports of it "
                              "can be found together)")
                               .arg(report.key),
                           this);
    key->setWordWrap(true);
    key->setTextInteractionFlags(Qt::TextSelectableByMouse);
    layout->addWidget(key);
  }
  QString whereText;
  if (toCloud) {
    // Who private means, and the organisation's policy.
    const QString privateMeans =
        m_cloud.organisation.isEmpty()
            ? tr("Private parts only you and MitCad's developers see.")
            : tr("Private parts only you, MitCad's developers and %1's admins and support contacts see.")
                  .arg(m_cloud.organisation.toHtmlEscaped());
    whereText = (m_cloud.account.isEmpty()
                     ? tr("Send uploads this report and the parts you keep checked to MitCad Cloud without an "
                          "account. Public parts show on MitCad's feedback board.")
                     : tr("Send uploads this report and the parts you keep checked to MitCad Cloud as %1. Public "
                          "parts show on MitCad's feedback board.")
                           .arg(m_cloud.account.toHtmlEscaped())) +
                QLatin1Char(' ') + privateMeans;
    if (!m_cloud.serviceNote.isEmpty()) {
      whereText += QLatin1Char(' ') + m_cloud.serviceNote.toHtmlEscaped();
    }
    if (m_cloud.forcedPrivate) {
      whereText += QLatin1Char(' ') + tr("%1 keeps reports private.").arg(m_cloud.organisation.toHtmlEscaped());
    }
  } else if (m_design.path.isEmpty() && !m_importedFile.isEmpty()) {
    // The imported file without the design's zip (mitcad#4670).
    whereText = tr("Send opens the issue form of %1 in your web browser with this report filled in. Nothing is "
                   "sent until you submit the form there. Issues are public. The imported file goes only into a "
                   "folder Send opens, which you attach or e-mail yourself.")
                    .arg(destination.toHtmlEscaped());
  } else {
    whereText = m_design.path.isEmpty()
                    ? tr("Send opens the issue form of %1 in your web browser with this report filled "
                         "in. Nothing is sent until you submit the form there. Issues are public. Your "
                         "design and its files are never attached.")
                          .arg(destination.toHtmlEscaped())
                    : tr("Send opens the issue form of %1 in your web browser with this report filled "
                         "in. Nothing is sent until you submit the form there. Issues are public. Your "
                         "design goes only into the zip, which you attach or e-mail yourself.")
                          .arg(destination.toHtmlEscaped());
  }
  auto* where = new QLabel(whereText, this);
  where->setObjectName(QStringLiteral("reportWhere"));
  where->setWordWrap(true);
  layout->addWidget(where);
  auto* buttons = new QDialogButtonBox(this);
  QPushButton* send = buttons->addButton(tr("&Send"), QDialogButtonBox::AcceptRole);
  send->setDefault(true);
  buttons->addButton(QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  // At most the screen's available area (mitcad#6373): the sections scroll,
  // Cancel and Send stay in sight below them.
  fitWindowToSize(this, QSize(760, 700));
  mac::styleDialogButtons(buttons, send, true);
  mac::styleDialog(this);
}

Report ReportPreviewDialog::report() const {
  Report edited = m_report;
  edited.title = m_title->text().trimmed();
  for (qsizetype i = 0; i < edited.sections.size(); ++i) {
    edited.sections[i].included = m_boxes[i]->isChecked();
    edited.sections[i].text = m_texts[i]->toPlainText();
  }
  return edited;
}

QImage ReportPreviewDialog::screenshot() const {
  return m_screenshotBox != nullptr && m_screenshotBox->isChecked() ? m_screenshot : QImage();
}

QString ReportPreviewDialog::logFile() const {
  return m_logFileBox != nullptr && m_logFileBox->isChecked() ? m_logFile : QString();
}

bool ReportPreviewDialog::designIncluded() const {
  return m_designBox != nullptr && m_design.error.isEmpty() && m_designBox->isChecked();
}

QStringList ReportPreviewDialog::sessionLogs() const {
  return m_sessionLogsBox != nullptr && m_sessionLogsBox->isChecked() ? m_sessionLogs : QStringList();
}

QString ReportPreviewDialog::importedFile() const {
  return m_importedBox != nullptr && m_importedBox->isEnabled() && m_importedBox->isChecked() ? m_importedFile
                                                                                               : QString();
}

bool ReportPreviewDialog::groupPublic(const QString& group) const {
  return !m_cloud.forcedPrivate && group != QLatin1String("design") && m_public.value(group, false);
}

bool ReportPreviewDialog::cloudRoute() const {
  return !m_cloud.account.isEmpty() || m_cloud.withoutAccount;
}

qint64 ReportPreviewDialog::sizeLimit() const {
  return cloudRoute() ? m_cloud.maxBytes : attachmentLimit();
}

QStringList ReportPreviewDialog::addedFiles() const {
  return m_filesBox != nullptr && m_filesBox->isChecked() ? m_cloud.files : QStringList();
}

void ReportPreviewDialog::addVisibility(QGroupBox* box, const QString& group) {
  auto* boxLayout = qobject_cast<QVBoxLayout*>(box->layout());
  if (boxLayout == nullptr) {
    return;
  }
  auto* row = new QHBoxLayout;
  if (group == QLatin1String("contact")) {
    auto* only = new QLabel(tr("Only MitCad's team sees it."), box);
    row->addWidget(only, 1);
    boxLayout->insertLayout(0, row);
    return;
  }
  if (group == QLatin1String("design")) {
    // Always private: no choice (owner 18.11.2026).
    auto* fixed = new QLabel(tr("Who sees it: Private (always)"), box);
    fixed->setObjectName(QStringLiteral("reportVisibility_design"));
    fixed->setToolTip(m_cloud.organisation.isEmpty()
                          ? tr("A design is always private: only you and MitCad's developers see it")
                          : tr("A design is always private: only you, MitCad's developers and %1's admins and support "
                               "see it")
                                .arg(m_cloud.organisation));
    row->addWidget(fixed, 1);
    boxLayout->insertLayout(0, row);
    return;
  }
  auto* label = new QLabel(tr("Who sees it:"), box);
  row->addWidget(label);
  auto* menu = new QComboBox(box);
  menu->setObjectName(QStringLiteral("reportVisibility_") + box->objectName().section(QLatin1Char('_'), 1));
  if (!m_cloud.forcedPrivate) {
    menu->addItem(tr("Public: everyone on the feedback board"), true);
  }
  menu->addItem(privateText(m_cloud.organisation), false);
  menu->setCurrentIndex(menu->findData(groupPublic(group)));
  if (m_cloud.forcedPrivate) {
    menu->setEnabled(false);
    menu->setToolTip(tr("%1 keeps reports private.").arg(m_cloud.organisation));
  } else if (group == QLatin1String("text")) {
    menu->setToolTip(tr("The report's text: private makes the whole report private"));
  }
  label->setBuddy(menu);
  row->addWidget(menu);
  row->addStretch(1);
  boxLayout->insertLayout(0, row);
  m_visibility.append(qMakePair(group, menu));
  connect(menu, &QComboBox::currentIndexChanged, this,
          [this, group, menu] { setGroupPublic(group, menu->currentData().toBool()); });
}

QString ReportPreviewDialog::privateText(const QString& organisation) {
  return organisation.isEmpty() ? tr("Private: you and MitCad's developers")
                                : tr("Private to %1 and MitCad's developers").arg(organisation);
}

void ReportPreviewDialog::setGroupPublic(const QString& group, bool on) {
  if (m_cloud.forcedPrivate || group == QLatin1String("design") || m_public.value(group) == on) {
    return;
  }
  m_public.insert(group, on);
  // Every section of the group shows the same choice.
  for (const auto& entry : std::as_const(m_visibility)) {
    QComboBox* menu = entry.second;
    if (entry.first == group && menu->currentData().toBool() != on) {
      const QSignalBlocker block(menu);
      menu->setCurrentIndex(menu->findData(on));
    }
  }
  qInfo().noquote() << QStringLiteral("Report visibility %1 %2").arg(group, on ? QStringLiteral("public")
                                                                              : QStringLiteral("private"));
}

void ReportPreviewDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  if (!testAttribute(Qt::WA_DontShowOnScreen)) {
    // As Send Feedback's form: the window frame is known once shown, on
    // some systems only a moment later.
    capWindowToScreen(this);
    keepWindowOnScreen(this);
    TestSync::singleShot(100, this, [this] { capWindowToScreen(this); });
  }
  TestSync::singleShot(100, this, [this] { logContent(); });
}

void ReportPreviewDialog::logContent() const {
  qInfo().noquote() << QStringLiteral("Report preview: %1").arg(m_title->text());
  // The limit each file is checked against (mitcad#5115): MitCad Cloud's
  // own to MitCad Cloud, the issue's on the e-mail route.
  qInfo().noquote() << QStringLiteral("Report size limit: %1 bytes, %2")
                           .arg(sizeLimit())
                           .arg(cloudRoute() ? QStringLiteral("MitCad Cloud") : QStringLiteral("the issue"));
  for (qsizetype i = 0; i < m_boxes.size(); ++i) {
    const QString id = m_report.sections[i].id;
    // The recent log by its length: its lines are in the log already.
    const QString text = m_texts[i]->toPlainText();
    qInfo().noquote() << QStringLiteral("Report section %1: %2")
                             .arg(id, id == QStringLiteral("log")
                                          ? QStringLiteral("%1 lines").arg(text.count(QLatin1Char('\n')) + 1)
                                          : oneLine(text));
    logPlace(QStringLiteral("Report section %1").arg(id), m_boxes[i], checkBoxRect(m_boxes[i]));
    logPlace(QStringLiteral("Report text %1").arg(id), m_texts[i], m_texts[i]->rect());
  }
  if (m_screenshotBox != nullptr) {
    qInfo().noquote() << QStringLiteral("Report section screenshot: %1x%2")
                             .arg(m_screenshot.width())
                             .arg(m_screenshot.height());
    logPlace(QStringLiteral("Report section screenshot"), m_screenshotBox, checkBoxRect(m_screenshotBox));
  }
  if (m_logFileBox != nullptr) {
    qInfo().noquote() << QStringLiteral("Report section logfile: %1").arg(m_logFile);
    logPlace(QStringLiteral("Report section logfile"), m_logFileBox, checkBoxRect(m_logFileBox));
  }
  if (m_designBox != nullptr) {
    if (m_design.error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Report section design: %1, %2 bytes%3")
                               .arg(logname::file(QFileInfo(m_design.path).fileName()))
                               .arg(m_design.size)
                               .arg(m_design.size > sizeLimit() ? QStringLiteral(", over the attachment limit")
                                                                 : QString());
    } else {
      qInfo().noquote() << QStringLiteral("Report section design: not made: %1").arg(logname::text(m_design.error));
    }
    logPlace(QStringLiteral("Report section design"), m_designBox, checkBoxRect(m_designBox));
  }
  if (m_importedBox != nullptr) {
    // By its size, never its name (mitcad#4670).
    const QFileInfo imported(m_importedFile);
    const bool several = cloudRoute() && !m_cloud.imported.files.isEmpty() && imported.isFile();
    const ImportedFilesNow now = several ? importedFilesNow(m_cloud.imported) : ImportedFilesNow();
    qInfo().noquote() << QStringLiteral("Report section imported: %1")
                             .arg(several ? QStringLiteral("%1 files, %2 bytes, packed when sent")
                                                .arg(now.files)
                                                .arg(now.bytes)
                                  : !imported.isFile() ? QStringLiteral("not there")
                                                     : QStringLiteral("%1 bytes%2")
                                                           .arg(imported.size())
                                                           .arg(imported.size() > sizeLimit()
                                                                    ? QStringLiteral(", over the attachment limit")
                                                                    : QString()));
    logPlace(QStringLiteral("Report section imported"), m_importedBox, checkBoxRect(m_importedBox));
  }
  if (m_sessionLogsBox != nullptr) {
    QStringList names;
    for (const QString& log : m_sessionLogs) {
      names << QFileInfo(log).fileName();
    }
    qInfo().noquote() << QStringLiteral("Report section sessionlogs: %1").arg(names.join(QStringLiteral(", ")));
    logPlace(QStringLiteral("Report section sessionlogs"), m_sessionLogsBox, checkBoxRect(m_sessionLogsBox));
  }
  if (!m_report.key.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Report key: mitcad-%1").arg(m_report.key);
  }
  if (!m_cloud.account.isEmpty() || m_cloud.withoutAccount) {
    QStringList groups;
    for (const QString& group : {QStringLiteral("text"), QStringLiteral("diagnostics"), QStringLiteral("screenshot"),
                                 QStringLiteral("logs"), QStringLiteral("design"), QStringLiteral("files")}) {
      groups << QStringLiteral("%1 %2").arg(group, groupPublic(group) ? QStringLiteral("public")
                                                                     : QStringLiteral("private"));
    }
    qInfo().noquote() << QStringLiteral("Report to MitCad Cloud %1%2: %3")
                             .arg(m_cloud.account.isEmpty() ? QStringLiteral("without an account")
                                                            : QStringLiteral("as %1").arg(m_cloud.account),
                                  m_cloud.forcedPrivate ? QStringLiteral(", private by policy") : QString(),
                                  groups.join(QStringLiteral(", ")));
    for (const auto& entry : m_visibility) {
      const QComboBox* menu = entry.second;
      logPlace(QStringLiteral("Report visibility %1").arg(menu->objectName().section(QLatin1Char('_'), 1)), menu,
               menu->rect());
    }
    if (m_filesBox != nullptr) {
      qInfo().noquote() << QStringLiteral("Report section files: %1").arg(m_cloud.files.size());
    }
    if (m_designBox != nullptr && m_design.error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Report visibility design: private (always)");
    }
    if (m_importedBox != nullptr && m_importedBox->isEnabled()) {
      qInfo().noquote() << QStringLiteral("Report visibility imported: private (always)");
    }
  }
}

} // namespace mitcad::report
