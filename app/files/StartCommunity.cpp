// SPDX-License-Identifier: MIT
#include "StartCommunity.hpp"

#include <algorithm>
#include <cstddef>
#include <functional>
#include <utility>
#include <vector>

#include <QAbstractButton>
#include <QButtonGroup>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFontMetrics>
#include <QGridLayout>
#include <QHelpEvent>
#include <QHBoxLayout>
#include <QIcon>
#include <QKeyEvent>
#include <QLabel>
#include <QLayout>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPixmap>
#include <QRegion>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QTimer>
#include <QToolButton>
#include <QToolTip>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudCommunity.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"
#include "CommunityTagLayout.hpp"

namespace mitcad {
namespace {

// The designs' cards' sizes (StartPage.cpp), so that both look alike.
constexpr int kRadius = kCardRadius;
constexpr int kPreviewWidth = 168;
constexpr int kPreviewHeight = 112;
constexpr int kCardWidth = 300;
// The cards' height: the picture's and room for the tags' line.
constexpr int kCardHeight = kPreviewHeight + 44;
// A tag pill's room beside its word, each side (mitcad#2386).
constexpr int kTagPadding = 8;
// Between a card's tag pills, across and down (the row spacing).
constexpr int kTagGap = 4;
// A picture of the details.
constexpr int kPictureWidth = 240;
constexpr int kPictureHeight = 160;
constexpr int kMostPictures = 3;
// The pause in the typing before the search is sent.
constexpr int kSearchPauseMs = 400;
// The next page is read when the column's end is this near the view's.
constexpr int kMoreMargin = 240;

QColor roleColor(ColorRole role, const QWidget* widget) { return themeColor(role, widget->palette()); }

QFont scaledFont(const QWidget* widget, double scale, bool bold) {
  QFont font = widget->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * scale);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(static_cast<int>(font.pixelSize() * scale + 0.5));
  }
  font.setBold(bold);
  return font;
}

// The control's centre in its window, while some of it is in sight.
bool placeOf(const QWidget* widget, QPoint* at) {
  if (widget == nullptr || !widget->isVisible()) {
    return false;
  }
  const QRegion visible = widget->visibleRegion();
  if (visible.isEmpty()) {
    return false;
  }
  *at = widget->mapTo(widget->window(), visible.boundingRect().center());
  return true;
}

QLabel* dimLabel(const QString& content, const QString& name, double scale) {
  auto* label = new QLabel(content);
  label->setObjectName(name);
  label->setWordWrap(true);
  label->setTextFormat(Qt::PlainText);
  label->setFont(scaledFont(label, scale, false));
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

// The category chips in rows that wrap at the column's width (as the
// Appearances panel's filter chips, docs/ui-conventions.md "Cards").
class ChipFlow : public QLayout {
public:
  ChipFlow(QWidget* parent, int spacing) : QLayout(parent), m_spacing(spacing) { setContentsMargins(0, 0, 0, 0); }
  ~ChipFlow() override {
    while (QLayoutItem* item = takeAt(0)) {
      delete item;
    }
  }
  void addItem(QLayoutItem* item) override { m_items.append(item); }
  int count() const override { return static_cast<int>(m_items.size()); }
  QLayoutItem* itemAt(int index) const override {
    return index >= 0 && index < m_items.size() ? m_items.at(index) : nullptr;
  }
  QLayoutItem* takeAt(int index) override { return index >= 0 && index < m_items.size() ? m_items.takeAt(index) : nullptr; }
  Qt::Orientations expandingDirections() const override { return {}; }
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override { return arrange(QRect(0, 0, width, 0), false); }
  void setGeometry(const QRect& rect) override {
    QLayout::setGeometry(rect);
    arrange(rect, true);
  }
  QSize sizeHint() const override { return minimumSize(); }
  QSize minimumSize() const override {
    QSize size(0, 0);
    for (const QLayoutItem* item : m_items) {
      size = size.expandedTo(item->minimumSize());
    }
    return size;
  }

private:
  int arrange(const QRect& rect, bool apply) const {
    int x = rect.x();
    int y = rect.y();
    int line = 0;
    for (QLayoutItem* item : m_items) {
      if (item->isEmpty()) {
        continue;
      }
      const QSize hint = item->sizeHint();
      if (x + hint.width() > rect.right() + 1 && line > 0) {
        x = rect.x();
        y += line + m_spacing;
        line = 0;
      }
      if (apply) {
        item->setGeometry(QRect(QPoint(x, y), hint));
      }
      x += hint.width() + m_spacing;
      line = std::max(line, hint.height());
    }
    return y + line - rect.y();
  }

  QList<QLayoutItem*> m_items;
  int m_spacing;
};

// A tag's pill (mitcad#2386): the look of the project card's tags (the
// hover fill, an 8 px radius, the small font), the accent's tint while it
// is under the pointer or focused.
void paintTagPill(QPainter& painter, const QRectF& box, const QString& tag, bool hot, const QWidget* widget) {
  QColor fill = roleColor(ColorRole::HoverFill, widget);
  if (hot) {
    fill = accentColor(widget->palette());
    fill.setAlpha(isDarkPalette(widget->palette()) ? 90 : 50);
  }
  painter.setPen(Qt::NoPen);
  painter.setBrush(fill);
  painter.drawRoundedRect(box, 8, 8);
  painter.setPen(roleColor(ColorRole::Text, widget));
  painter.drawText(box, Qt::AlignCenter, tag);
}

// A tag of the details as a button: a click narrows the gallery to it.
class TagButton : public QAbstractButton {
public:
  explicit TagButton(const QString& tag, QWidget* parent = nullptr) : QAbstractButton(parent) {
    setText(tag);
    setFont(scaledFont(this, 0.85, false));
    setAccessibleName(tag);
    setToolTip(QCoreApplication::translate("StartCommunity", "Shows the publications tagged %1").arg(tag));
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return QSize(metrics.horizontalAdvance(text()) + 2 * kTagPadding, metrics.height() + 4);
  }

protected:
  bool event(QEvent* event) override {
    switch (event->type()) {
    case QEvent::HoverEnter:
    case QEvent::HoverLeave:
    case QEvent::FocusIn:
    case QEvent::FocusOut:
      update();
      break;
    default:
      break;
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setFont(font());
    paintTagPill(painter, QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), text(),
                 underMouse() || hasFocus() || isDown(), this);
  }
};

// A publication's card, in the style of the designs' cards: the thumbnail
// (else the community's icon on a quiet box), the title, the license on
// the accent's pill, the author and the category, and its tags as small
// pills that narrow the gallery to the one clicked (mitcad#2386).
class CommunityCard : public QAbstractButton {
public:
  CommunityCard(const community::Card& card, const QString& license, std::function<void(const QString&)> onTag,
                QWidget* parent = nullptr)
      : QAbstractButton(parent), m_card(card), m_license(license), m_onTag(std::move(onTag)) {
    setText(card.title);
    setAccessibleName(card.title);
    setAccessibleDescription(QCoreApplication::translate("StartCommunity", "By %1, %2").arg(card.author, license));
    if (!card.summary.isEmpty()) {
      setToolTip(card.summary.left(100));
    }
    setAttribute(Qt::WA_Hover);
    setMouseTracking(true);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  const community::Card& card() const { return m_card; }

  void setPicture(const QString& path) {
    m_picture = path.isEmpty() ? QPixmap() : QPixmap(path);
    update();
  }
  bool hasPicture() const { return !m_picture.isNull(); }

  QSize sizeHint() const override { return QSize(380, kCardHeight); }
  QSize minimumSizeHint() const override { return QSize(kCardWidth, kCardHeight); }

  // The tags' pills on the card (mitcad#2484): as many as its width and
  // the lines left under the texts hold, in their order; the rest behind a
  // "+N" pill (more, empty when every tag is shown), whose click opens the
  // details as the card's does, where every tag is a button.
  struct TagPills {
    QVector<QPair<QRect, QString>> shown;
    QStringList hidden;
    QRect more;
  };
  TagPills tagPills() const {
    TagPills out;
    const QFontMetrics metrics(scaledFont(this, 0.85, false));
    const int pillHeight = metrics.height() + 4;
    const int top = tagsTop();
    // The lines down to the picture's bottom edge, so that every card of a
    // row keeps its height.
    const int lines = std::max(0, (height() - 10 - top + kTagGap) / (pillHeight + kTagGap));
    const auto pillWidth = [&metrics](const QString& words) {
      return metrics.horizontalAdvance(words) + 2 * kTagPadding;
    };
    std::vector<int> widths;
    widths.reserve(static_cast<std::size_t>(m_card.tags.size()));
    for (const QString& tag : m_card.tags) {
      widths.push_back(pillWidth(tag));
    }
    const community::TagLayout laid =
        community::layoutTags(widths, width() - 12 - textLeft(), lines, kTagGap,
                              [&pillWidth](int hidden) { return pillWidth(moreText(hidden)); });
    const auto place = [&](const community::TagSlot& slot) {
      return QRect(textLeft() + slot.x, top + slot.line * (pillHeight + kTagGap), slot.width, pillHeight);
    };
    for (std::size_t index = 0; index < laid.shown.size(); ++index) {
      out.shown.append(qMakePair(place(laid.shown[index]), m_card.tags.at(static_cast<int>(index))));
    }
    out.hidden = m_card.tags.mid(static_cast<int>(laid.shown.size()));
    if (laid.more.width > 0) {
      out.more = place(laid.more);
    }
    return out;
  }

  // The "+N" pill's words.
  static QString moreText(int hidden) { return QStringLiteral("+%1").arg(hidden); }

protected:
  bool event(QEvent* event) override {
    switch (event->type()) {
    case QEvent::HoverLeave:
      m_hotTag.clear();
      m_hotMore = false;
      update();
      break;
    case QEvent::HoverEnter:
    case QEvent::FocusIn:
    case QEvent::FocusOut:
      update();
      break;
    case QEvent::ToolTip: {
      // The "+N" pill names the tags behind it.
      const auto* help = static_cast<QHelpEvent*>(event);
      const TagPills pills = tagPills();
      if (!pills.more.isEmpty() && pills.more.contains(help->pos())) {
        QToolTip::showText(help->globalPos(),
                           QCoreApplication::translate("StartCommunity", "More tags: %1")
                               .arg(pills.hidden.join(QStringLiteral(", "))),
                           this, pills.more);
        return true;
      }
      break;
    }
    case QEvent::ShortcutOverride: {
      // Enter is the card's (it opens the details), never a shortcut's.
      const auto* key = static_cast<QKeyEvent*>(event);
      if ((key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) &&
          (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
        event->accept();
        return true;
      }
      break;
    }
    default:
      break;
    }
    return QAbstractButton::event(event);
  }

  void keyPressEvent(QKeyEvent* event) override {
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) &&
        (event->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
      event->accept();
      click();
      return;
    }
    QAbstractButton::keyPressEvent(event);
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    const QPoint at = event->position().toPoint();
    const QString hot = tagAt(at);
    const QRect more = tagPills().more;
    const bool hotMore = !more.isEmpty() && more.contains(at);
    if (hot != m_hotTag || hotMore != m_hotMore) {
      m_hotTag = hot;
      m_hotMore = hotMore;
      update();
    }
    QAbstractButton::mouseMoveEvent(event);
  }

  // A click on a tag's pill narrows the gallery to it instead of opening
  // the details; one on the "+N" pill opens them, as the card does.
  void mouseReleaseEvent(QMouseEvent* event) override {
    const QString tag = event->button() == Qt::LeftButton ? tagAt(event->position().toPoint()) : QString();
    if (!tag.isEmpty() && isDown()) {
      setDown(false);
      event->accept();
      if (m_onTag) {
        m_onTag(tag);
      }
      return;
    }
    QAbstractButton::mouseReleaseEvent(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    painter.setPen(QPen(hasFocus() ? accentColor(palette()) : roleColor(ColorRole::Line, this), hasFocus() ? 2 : 1));
    painter.setBrush(roleColor(ColorRole::Raised, this));
    painter.drawRoundedRect(box, kRadius, kRadius);
    if (underMouse() || isDown()) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(roleColor(ColorRole::HoverFill, this));
      painter.drawRoundedRect(box, kRadius, kRadius);
    }
    const QRect picture(10, 10, kPreviewWidth, height() - 20);
    painter.setPen(Qt::NoPen);
    painter.setBrush(roleColor(ColorRole::Surface, this));
    painter.drawRoundedRect(QRectF(picture), kControlRadius, kControlRadius);
    if (!m_picture.isNull()) {
      const QPixmap scaled =
          m_picture.scaled(picture.size() * devicePixelRatioF(), Qt::KeepAspectRatio, Qt::SmoothTransformation);
      const QSizeF drawn = QSizeF(scaled.size()) / devicePixelRatioF();
      QPainterPath clip;
      clip.addRoundedRect(QRectF(picture), kControlRadius, kControlRadius);
      painter.save();
      painter.setClipPath(clip);
      painter.drawPixmap(QRectF(QPointF(picture.center().x() - drawn.width() / 2.0 + 0.5,
                                        picture.center().y() - drawn.height() / 2.0 + 0.5),
                                drawn),
                         scaled, QRectF(QPointF(0, 0), QSizeF(scaled.size())));
      painter.restore();
    } else {
      const int glyph = 40;
      themeIcon(QStringLiteral("community"))
          .paint(&painter, QRect(picture.center().x() - glyph / 2, picture.center().y() - glyph / 2, glyph, glyph),
                 Qt::AlignCenter, QIcon::Disabled);
    }
    const int left = picture.right() + 14;
    const int room = std::max(10, width() - 12 - left);
    const QFont titleFont = scaledFont(this, 1.08, true);
    const QFont smallFont = scaledFont(this, 0.92, false);
    const QFontMetrics titleMetrics(titleFont);
    const QFontMetrics smallMetrics(smallFont);
    int top = 14;
    painter.setFont(titleFont);
    painter.setPen(roleColor(ColorRole::Text, this));
    painter.drawText(QRect(left, top, room, titleMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter,
                     titleMetrics.elidedText(m_card.title, Qt::ElideRight, room));
    top += titleMetrics.height() + 6;
    // The license on a pill in the accent's tint, as a design's type.
    painter.setFont(smallFont);
    const QString license = smallMetrics.elidedText(m_license, Qt::ElideRight, room - 14);
    const int pillWidth = smallMetrics.horizontalAdvance(license) + 14;
    const QRectF pill(left, top, pillWidth, smallMetrics.height() + 4);
    QColor tint = accentColor(palette());
    tint.setAlpha(isDarkPalette(palette()) ? 70 : 38);
    painter.setPen(Qt::NoPen);
    painter.setBrush(tint);
    painter.drawRoundedRect(pill, pill.height() / 2, pill.height() / 2);
    painter.setPen(roleColor(ColorRole::Text, this));
    painter.drawText(pill, Qt::AlignCenter, license);
    top += static_cast<int>(pill.height()) + 8;
    const int glyph = 16;
    const int textLeft = left + glyph + 8;
    const int textWidth = std::max(10, width() - 12 - textLeft);
    painter.setPen(roleColor(ColorRole::TextSecondary, this));
    const auto line = [&](const QString& iconName, const QString& words) {
      if (words.isEmpty()) {
        return;
      }
      themeIcon(iconName).paint(&painter, QRect(left, top, glyph, glyph));
      painter.drawText(QRect(textLeft, top - 2, textWidth, glyph + 4), Qt::AlignLeft | Qt::AlignVCenter,
                       smallMetrics.elidedText(words, Qt::ElideRight, textWidth));
      top += glyph + 8;
    };
    line(QStringLiteral("community"), m_card.author);
    line(QStringLiteral("folder"), m_card.category);
    painter.setFont(scaledFont(this, 0.85, false));
    const TagPills pills = tagPills();
    for (const auto& entry : pills.shown) {
      paintTagPill(painter, QRectF(entry.first).adjusted(0.5, 0.5, -0.5, -0.5), entry.second,
                   entry.second == m_hotTag, this);
    }
    if (!pills.more.isEmpty()) {
      paintTagPill(painter, QRectF(pills.more).adjusted(0.5, 0.5, -0.5, -0.5),
                   moreText(static_cast<int>(pills.hidden.size())), m_hotMore, this);
    }
  }

private:
  // Where the texts beside the picture start.
  static int textLeft() { return 10 + kPreviewWidth + 14; }

  // The tags' line: under the title, the license's pill and the author's
  // and the category's lines, as paintEvent places them.
  int tagsTop() const {
    const QFontMetrics titleMetrics(scaledFont(this, 1.08, true));
    const QFontMetrics smallMetrics(scaledFont(this, 0.92, false));
    int top = 14 + titleMetrics.height() + 6 + smallMetrics.height() + 4 + 8;
    for (const QString& words : {m_card.author, m_card.category}) {
      if (!words.isEmpty()) {
        top += 16 + 8;
      }
    }
    return top;
  }

  QString tagAt(const QPoint& at) const {
    for (const auto& entry : tagPills().shown) {
      if (entry.first.contains(at)) {
        return entry.second;
      }
    }
    return {};
  }

  community::Card m_card;
  QString m_license;
  std::function<void(const QString&)> m_onTag;
  QString m_hotTag; // the tag under the pointer
  bool m_hotMore = false; // the "+N" pill under the pointer
  QPixmap m_picture;
};

} // namespace

StartCommunity::StartCommunity(QScrollArea* scroll, Host host, QWidget* parent)
    : QWidget(parent), m_scroll(scroll), m_host(std::move(host)) {
  setObjectName(QStringLiteral("startCommunity"));
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(10);

  // The gallery: the title, the chips, the cards.
  m_gallery = new QWidget;
  m_gallery->setObjectName(QStringLiteral("startCommunityGallery"));
  auto* galleryColumn = new QVBoxLayout(m_gallery);
  galleryColumn->setContentsMargins(0, 0, 0, 0);
  galleryColumn->setSpacing(10);
  auto* title = new QLabel(tr("Community"));
  title->setObjectName(QStringLiteral("startCommunityTitle"));
  title->setFont(scaledFont(title, 1.3, true));
  galleryColumn->addWidget(title);
  m_chips = new QWidget;
  m_chips->setObjectName(QStringLiteral("startCommunityChips"));
  m_chipLayout = new ChipFlow(m_chips, 4);
  m_chipGroup = new QButtonGroup(this);
  m_chipGroup->setExclusive(true);
  m_chips->hide();
  galleryColumn->addWidget(m_chips);
  m_cardsArea = new QWidget;
  m_cardsArea->setObjectName(QStringLiteral("startCommunityCards"));
  m_cardGrid = new QGridLayout(m_cardsArea);
  m_cardGrid->setContentsMargins(0, 0, 0, 0);
  m_cardGrid->setHorizontalSpacing(12);
  m_cardGrid->setVerticalSpacing(10);
  galleryColumn->addWidget(m_cardsArea);
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("startCommunityStatus"));
  m_status->setWordWrap(true);
  m_status->setAlignment(Qt::AlignCenter);
  m_status->setMinimumHeight(80);
  setRoleStyleSheet(m_status, ColorRole::TextSecondary);
  galleryColumn->addWidget(m_status);
  m_more = dimLabel(tr("Reading more publications…"), QStringLiteral("startCommunityMore"), 0.92);
  m_more->setAlignment(Qt::AlignCenter);
  m_more->hide();
  galleryColumn->addWidget(m_more);
  column->addWidget(m_gallery);

  // The details, in place of the gallery.
  m_details = new QWidget;
  m_details->setObjectName(QStringLiteral("startCommunityDetails"));
  auto* detailsColumn = new QVBoxLayout(m_details);
  detailsColumn->setContentsMargins(0, 0, 0, 0);
  detailsColumn->setSpacing(10);
  auto* crumbRow = new QHBoxLayout;
  crumbRow->setSpacing(2);
  m_crumb = new QToolButton;
  m_crumb->setObjectName(QStringLiteral("startCommunityCrumb"));
  m_crumb->setText(tr("Community"));
  m_crumb->setIcon(themeIcon(QStringLiteral("community")));
  m_crumb->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  m_crumb->setAutoRaise(true);
  m_crumb->setCursor(Qt::PointingHandCursor);
  m_crumb->setFocusPolicy(Qt::StrongFocus);
  m_crumb->setFont(scaledFont(m_crumb, 1.2, false));
  m_crumb->setToolTip(tr("Back to the community's publications"));
  connect(m_crumb, &QToolButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Start page community: back to the gallery");
    showGallery();
  });
  crumbRow->addWidget(m_crumb);
  auto* separator = new QLabel(QString(QChar(0x203A)));
  separator->setFont(scaledFont(separator, 1.2, false));
  setRoleStyleSheet(separator, ColorRole::TextSecondary);
  crumbRow->addWidget(separator);
  m_detailsTitle = new QLabel;
  m_detailsTitle->setObjectName(QStringLiteral("startCommunityDetailsTitle"));
  m_detailsTitle->setTextFormat(Qt::PlainText);
  m_detailsTitle->setFont(scaledFont(m_detailsTitle, 1.2, true));
  crumbRow->addWidget(m_detailsTitle, 1);
  detailsColumn->addLayout(crumbRow);
  m_pictureRow = new QHBoxLayout;
  m_pictureRow->setSpacing(10);
  m_pictureRow->addStretch(1);
  detailsColumn->addLayout(m_pictureRow);
  m_byline = dimLabel(QString(), QStringLiteral("startCommunityByline"), 0.92);
  detailsColumn->addWidget(m_byline);
  m_description = new QLabel;
  m_description->setObjectName(QStringLiteral("startCommunityDescription"));
  m_description->setWordWrap(true);
  m_description->setTextFormat(Qt::PlainText); // as written, never markup
  m_description->setTextInteractionFlags(Qt::TextSelectableByMouse);
  detailsColumn->addWidget(m_description);
  // The tags: "Tags" and a button per tag (mitcad#2386).
  m_tagsRow = new QWidget;
  m_tagsRow->setObjectName(QStringLiteral("startCommunityTags"));
  m_tagsLayout = new ChipFlow(m_tagsRow, 4);
  auto* tagsLabel = dimLabel(tr("Tags"), QStringLiteral("startCommunityTagsLabel"), 0.92);
  tagsLabel->setWordWrap(false);
  m_tagsLayout->addWidget(tagsLabel);
  detailsColumn->addWidget(m_tagsRow);
  m_license = new QLabel;
  m_license->setObjectName(QStringLiteral("startCommunityLicense"));
  m_license->setWordWrap(true);
  m_license->setTextFormat(Qt::PlainText);
  detailsColumn->addWidget(m_license);
  // Which design Open opens, where the publication has several
  // (mitcad#2978).
  m_design = new QComboBox;
  m_design->setObjectName(QStringLiteral("startCommunityDesign"));
  m_design->setAccessibleName(tr("Design"));
  m_design->setToolTip(tr("The design Open shows"));
  m_design->setSizeAdjustPolicy(QComboBox::AdjustToContents);
  m_design->hide();
  auto* designRow = new QHBoxLayout;
  designRow->setSpacing(8);
  designRow->addWidget(dimLabel(tr("Design"), QStringLiteral("startCommunityDesignLabel"), 0.92), 0);
  designRow->addWidget(m_design, 0);
  designRow->addStretch(1);
  auto* designBox = new QWidget;
  designBox->setObjectName(QStringLiteral("startCommunityDesignRow"));
  designRow->setContentsMargins(0, 0, 0, 0);
  designBox->setLayout(designRow);
  designBox->hide();
  detailsColumn->addWidget(designBox);
  auto* buttons = new QHBoxLayout;
  buttons->setSpacing(8);
  auto* primary = new CapsuleButton(tr("Copy to My Projects"), true);
  primary->setObjectName(QStringLiteral("startCommunityPrimary"));
  primary->setFocusPolicy(Qt::StrongFocus);
  m_primary = primary;
  connect(m_primary, &QAbstractButton::clicked, this, [this] { primaryClicked(); });
  buttons->addWidget(m_primary);
  // Open, for everyone: the publication is public (mitcad#2978).
  auto* open = new CapsuleButton(tr("Open"));
  open->setObjectName(QStringLiteral("startCommunityOpen"));
  open->setFocusPolicy(Qt::StrongFocus);
  open->setToolTip(tr("Opens it read-only in a tab of its own, without copying it into your projects"));
  m_open = open;
  connect(m_open, &QAbstractButton::clicked, this, [this] { openClicked(); });
  buttons->addWidget(m_open);
  auto* web = new CapsuleButton(tr("View on the Web"));
  web->setObjectName(QStringLiteral("startCommunityWeb"));
  web->setFocusPolicy(Qt::StrongFocus);
  web->setToolTip(tr("Opens the publication's page in the web browser"));
  m_web = web;
  connect(m_web, &QAbstractButton::clicked, this, [this] {
    const QString url = m_publication.url;
    qInfo().noquote() << QStringLiteral("Start page community: web %1").arg(m_publication.shortId);
    if (!url.isEmpty() && m_host.openUrl) {
      QTimer::singleShot(0, this, [this, url] { m_host.openUrl(url); });
    }
  });
  buttons->addWidget(m_web);
  buttons->addStretch(1);
  detailsColumn->addLayout(buttons);
  m_offerLine = dimLabel(QString(), QStringLiteral("startCommunityOffer"), 0.92);
  detailsColumn->addWidget(m_offerLine);
  column->addWidget(m_details);
  m_details->hide();

  // The notice of a failed call, quiet, with Retry: under the gallery's or
  // the details' content.
  m_notice = new QWidget;
  m_notice->setObjectName(QStringLiteral("startCommunityNotice"));
  auto* noticeRow = new QHBoxLayout(m_notice);
  noticeRow->setContentsMargins(0, 0, 0, 0);
  noticeRow->setSpacing(8);
  auto* noticeIcon = new QLabel;
  noticeIcon->setPixmap(themeIcon(QStringLiteral("warning")).pixmap(uiIconSize(16, 16)));
  noticeRow->addWidget(noticeIcon, 0, Qt::AlignVCenter);
  m_noticeText = dimLabel(QString(), QStringLiteral("startCommunityNoticeText"), 0.92);
  noticeRow->addWidget(m_noticeText, 1, Qt::AlignVCenter);
  auto* retry = new CapsuleButton(tr("Retry"));
  retry->setObjectName(QStringLiteral("startCommunityRetry"));
  retry->setFocusPolicy(Qt::StrongFocus);
  retry->setToolTip(tr("Asks MitCad Cloud again"));
  m_retry = retry;
  connect(m_retry, &QAbstractButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Start page community: retry");
    std::function<void()> run = m_retryRun;
    setNotice(QString(), {});
    if (run) {
      run();
    }
  });
  noticeRow->addWidget(m_retry, 0, Qt::AlignVCenter);
  column->addWidget(m_notice);
  m_notice->hide();
  column->addStretch(1);

  m_searchTimer = new QTimer(this);
  m_searchTimer->setSingleShot(true);
  m_searchTimer->setInterval(kSearchPauseMs);
  connect(m_searchTimer, &QTimer::timeout, this, [this] {
    if (m_pendingText == m_text && m_loaded) {
      return;
    }
    m_text = m_pendingText;
    if (m_detailsShown) {
      showGallery();
    }
    load(false);
  });

  if (m_scroll != nullptr) {
    connect(m_scroll->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { maybeMore(); });
    connect(m_scroll->verticalScrollBar(), &QScrollBar::rangeChanged, this, [this] { maybeMore(); });
  }
  for (QWidget* control : {static_cast<QWidget*>(m_crumb), static_cast<QWidget*>(m_primary),
                           static_cast<QWidget*>(m_open), static_cast<QWidget*>(m_design),
                           static_cast<QWidget*>(m_web), static_cast<QWidget*>(m_retry)}) {
    watch(control);
  }
}

CloudCommunity* StartCommunity::cloud() const { return m_host.community ? m_host.community() : nullptr; }

void StartCommunity::watch(QWidget* widget) {
  new PlaceWatcher(widget, [this] { placesChanged(); });
}

void StartCommunity::placesChanged() {
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartCommunity::showView(bool logAgain) {
  CloudCommunity* community = cloud();
  if (community == nullptr || !community->enabled()) {
    return;
  }
  loadMeta();
  if (!m_loaded && !m_loading) {
    load(false);
  }
  // Each choice of the row logs its cards again.
  if (logAgain) {
    m_loggedCards.clear();
    m_loggedDetails.clear();
  }
  logCards();
}

void StartCommunity::setSearch(const QString& search) {
  m_pendingText = search.trimmed();
  if (m_pendingText == m_text && !m_searchTimer->isActive()) {
    return;
  }
  m_searchTimer->start();
}

void StartCommunity::reset() {
  ++m_generation;
  ++m_metaGeneration;
  m_searchTimer->stop();
  m_meta = community::Meta();
  m_metaAsked = false;
  m_text.clear();
  m_pendingText.clear();
  m_category.clear();
  m_tags.clear();
  m_loaded = false;
  m_loading = false;
  m_nextCursor.clear();
  m_total = 0;
  m_copying = false;
  m_opening = false;
  m_publicationRead = false;
  m_detailsRef.clear();
  m_loggedCards.clear();
  m_loggedDetails.clear();
  clearCards();
  rebuildChips();
  setNotice(QString(), {});
  m_status->clear();
  m_more->hide();
  showGallery();
}

void StartCommunity::accountChanged() {
  if (m_detailsShown && m_publicationRead) {
    fillOffer();
  }
}

void StartCommunity::loadMeta() {
  CloudCommunity* community = cloud();
  if (m_metaAsked || community == nullptr) {
    return;
  }
  m_metaAsked = true;
  const int generation = m_metaGeneration;
  community->meta([this, generation](const community::Meta& meta, const QString& error) {
    if (generation != m_metaGeneration) {
      return;
    }
    if (!error.isEmpty()) {
      // Asked again with the next page or Retry; the cards show without
      // their chips meanwhile. The details wait for it (what the license
      // allows): the notice there.
      m_metaAsked = false;
      if (m_detailsShown && m_publicationRead) {
        setNotice(error, [this] { loadMeta(); });
      }
      return;
    }
    m_meta = meta;
    qInfo().noquote() << QStringLiteral("Start page community: categories %1")
                             .arg(meta.categories.isEmpty() ? QStringLiteral("none")
                                                            : meta.categories.join(QStringLiteral(" | ")));
    rebuildChips();
    // The cards' licenses by their names now.
    const QVector<community::Card> cards = m_cards;
    clearCards();
    addCards(cards);
    if (m_detailsShown && m_publicationRead) {
      showDetails();
    }
  });
}

void StartCommunity::rebuildChips() {
  for (const auto& chip : std::as_const(m_chipButtons)) {
    if (chip.first) {
      m_chipGroup->removeButton(chip.first);
      chip.first->hide();
      chip.first->deleteLater();
    }
  }
  m_chipButtons.clear();
  for (const auto& chip : std::as_const(m_tagChips)) {
    if (chip.first) {
      chip.first->hide();
      chip.first->deleteLater();
    }
  }
  m_tagChips.clear();
  m_chips->setVisible(!m_meta.categories.isEmpty() || !m_tags.isEmpty());
  QStringList categories;
  if (!m_meta.categories.isEmpty()) {
    categories << QString() << m_meta.categories;
  }
  for (const QString& category : std::as_const(categories)) {
    auto* chip = new QToolButton;
    chip->setObjectName(QStringLiteral("startCommunityChip"));
    chip->setText(category.isEmpty() ? tr("All") : category);
    chip->setCheckable(true);
    chip->setAutoRaise(true);
    chip->setCursor(Qt::PointingHandCursor);
    chip->setFocusPolicy(Qt::StrongFocus);
    chip->setChecked(category == m_category);
    m_chipGroup->addButton(chip);
    m_chipLayout->addWidget(chip);
    connect(chip, &QToolButton::clicked, this, [this, category] { chooseCategory(category); });
    m_chipButtons.append(qMakePair(QPointer<QAbstractButton>(chip), category));
    watch(chip);
  }
  // The tags chosen after the categories (mitcad#2386): checked, each with
  // its × after the word; a click takes it away.
  for (const QString& tag : std::as_const(m_tags)) {
    auto* chip = new QToolButton;
    chip->setObjectName(QStringLiteral("startCommunityTagChip"));
    chip->setText(tag);
    chip->setIcon(themeIcon(QStringLiteral("close")));
    chip->setIconSize(uiIconSize(14, 14));
    chip->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    chip->setLayoutDirection(Qt::RightToLeft);
    chip->setCheckable(true);
    chip->setChecked(true);
    chip->setAutoRaise(true);
    chip->setCursor(Qt::PointingHandCursor);
    chip->setFocusPolicy(Qt::StrongFocus);
    chip->setAccessibleName(tr("Tag %1").arg(tag));
    chip->setToolTip(tr("Shows the publications without the tag %1 again").arg(tag));
    m_chipLayout->addWidget(chip);
    connect(chip, &QToolButton::clicked, this, [this, tag] { removeTag(tag); });
    m_tagChips.append(qMakePair(QPointer<QAbstractButton>(chip), tag));
    watch(chip);
  }
  placesChanged();
}

void StartCommunity::addTag(const QString& tag) {
  if (m_detailsShown) {
    showGallery();
  }
  if (tag.isEmpty() || m_tags.contains(tag)) {
    return;
  }
  // The service narrows by five at most.
  if (m_tags.size() >= community::kMostTags) {
    qInfo().noquote() << QStringLiteral("Start page community tag: %1 (five chosen already)").arg(tag);
    return;
  }
  m_tags << tag;
  qInfo().noquote() << QStringLiteral("Start page community tag: %1").arg(tag);
  rebuildChips();
  load(false);
}

void StartCommunity::removeTag(const QString& tag) {
  if (!m_tags.removeAll(tag)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page community tag removed: %1").arg(tag);
  // Once the click is done: the chip itself goes.
  TestSync::singleShot(0, this, [this] {
    rebuildChips();
    load(false);
  });
}

void StartCommunity::fillDetailsTags(const QStringList& tags) {
  for (const auto& button : std::as_const(m_detailsTags)) {
    if (button.first) {
      button.first->hide();
      m_tagsLayout->removeWidget(button.first);
      button.first->deleteLater();
    }
  }
  m_detailsTags.clear();
  for (const QString& tag : tags) {
    auto* button = new TagButton(tag);
    button->setObjectName(QStringLiteral("startCommunityDetailsTag"));
    m_tagsLayout->addWidget(button);
    connect(button, &QAbstractButton::clicked, this, [this, tag] {
      // Once the click is done: the details make way for the gallery.
      TestSync::singleShot(0, this, [this, tag] { addTag(tag); });
    });
    m_detailsTags.append(qMakePair(QPointer<QAbstractButton>(button), tag));
    watch(button);
  }
  m_tagsRow->setVisible(!tags.isEmpty());
}

void StartCommunity::chooseCategory(const QString& category) {
  qInfo().noquote() << QStringLiteral("Start page community chip: %1")
                           .arg(category.isEmpty() ? QStringLiteral("All") : category);
  for (const auto& chip : std::as_const(m_chipButtons)) {
    if (chip.first) {
      chip.first->setChecked(chip.second == category);
    }
  }
  if (category == m_category && m_loaded) {
    return;
  }
  m_category = category;
  load(false);
}

void StartCommunity::load(bool more) {
  CloudCommunity* community = cloud();
  if (community == nullptr || !community->enabled()) {
    return;
  }
  if (more && (m_nextCursor.isEmpty() || m_loading)) {
    return;
  }
  if (!more) {
    ++m_generation; // an earlier search's answer is dropped
    m_nextCursor.clear();
    m_loaded = false;
    clearCards();
    m_status->setText(tr("Reading the community's publications…"));
    m_status->show();
    m_loggedCards.clear();
  } else {
    m_more->show();
  }
  setNotice(QString(), {});
  loadMeta();
  m_loading = true;
  const int generation = m_generation;
  community::Query query;
  query.text = m_text;
  query.category = m_category;
  query.tags = m_tags;
  query.cursor = more ? m_nextCursor : QString();
  community->search(query, [this, generation, more](const community::Page& page, const QString& error) {
    if (generation != m_generation) {
      return;
    }
    m_loading = false;
    m_more->hide();
    if (!error.isEmpty()) {
      m_status->setVisible(!more);
      m_status->clear();
      setNotice(error, [this, more] { load(more); });
      return;
    }
    m_loaded = true;
    m_total = page.total;
    m_nextCursor = page.nextCursor;
    addCards(page.cards);
    m_status->setText(m_text.isEmpty() && m_category.isEmpty() && m_tags.isEmpty()
                          ? tr("Nothing is published in the community yet.")
                          : tr("No publications match."));
    m_status->setVisible(m_cards.isEmpty());
    logCards();
    // A page that does not fill the column: the next one at once.
    TestSync::singleShot(0, this, [this] { maybeMore(); });
  });
}

void StartCommunity::clearCards() {
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (widget) {
      widget->hide();
      m_cardGrid->removeWidget(widget);
      widget->deleteLater();
    }
  }
  m_cardWidgets.clear();
  m_cards.clear();
  m_cardColumns = 0;
}

void StartCommunity::addCards(const QVector<community::Card>& cards) {
  CloudCommunity* community = cloud();
  for (const community::Card& entry : cards) {
    m_cards << entry;
    // A tag's pill narrows the gallery to it, once the click is done (the
    // cards are made again).
    const auto onTag = [this](const QString& tag) {
      TestSync::singleShot(0, this, [this, tag] { addTag(tag); });
    };
    auto* card = new CommunityCard(entry, community::licenceName(m_meta, entry.licence), onTag);
    card->setObjectName(QStringLiteral("startCommunityCard"));
    const QString ref = entry.shortId;
    connect(card, &QAbstractButton::clicked, this, [this, ref] {
      qInfo().noquote() << QStringLiteral("Start page community: card %1").arg(ref);
      openDetails(ref);
    });
    m_cardWidgets.append(card);
    watch(card);
    // The thumbnail: kept on this computer, else fetched once.
    if (community != nullptr && entry.thumbnailOrd >= 0) {
      const QPointer<CommunityCard> guard(card);
      const int generation = m_generation;
      community->picture(ref, entry.thumbnailOrd, [this, guard, ref, generation](const QString& path) {
        if (guard == nullptr || generation != m_generation || path.isEmpty()) {
          return;
        }
        guard->setPicture(path);
        if (guard->hasPicture()) {
          qInfo().noquote() << QStringLiteral("Start page community picture: %1").arg(ref);
        }
      });
    }
  }
  m_cardsArea->setVisible(!m_cards.isEmpty());
  m_cardColumns = 0;
  layoutCards();
  placesChanged();
}

void StartCommunity::layoutCards() {
  const int across = width() > 0 ? width() : 2 * kCardWidth + 12;
  const int columns = std::clamp((across + 12) / (kCardWidth + 12), 1, 3);
  if (columns == m_cardColumns) {
    return;
  }
  m_cardColumns = columns;
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (widget) {
      m_cardGrid->removeWidget(widget);
    }
  }
  int index = 0;
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (widget) {
      m_cardGrid->addWidget(widget, index / columns, index % columns);
      ++index;
    }
  }
  for (int column = 0; column < 3; ++column) {
    m_cardGrid->setColumnStretch(column, column < columns ? 1 : 0);
  }
}

void StartCommunity::logCards() {
  if (isHidden() || !m_loaded) {
    return;
  }
  const QString line = community::cardsLine(m_cards, m_total);
  if (line != m_loggedCards) {
    m_loggedCards = line;
    qInfo().noquote() << line;
  }
}

void StartCommunity::maybeMore() {
  if (!isVisible() || m_detailsShown || m_loading || m_nextCursor.isEmpty() || m_scroll == nullptr ||
      !m_notice->isHidden()) {
    return;
  }
  // The cards' end within reach of the view's.
  const int end = m_cardsArea->mapTo(m_scroll->viewport(), QPoint(0, m_cardsArea->height())).y();
  if (end <= m_scroll->viewport()->height() + kMoreMargin) {
    load(true);
  }
}

void StartCommunity::setNotice(const QString& notice, std::function<void()> retry) {
  m_retryRun = std::move(retry);
  m_noticeText->setText(notice);
  m_notice->setVisible(!notice.isEmpty());
  m_retry->setVisible(!notice.isEmpty() && m_retryRun != nullptr);
  // Logged when it comes and when it goes.
  if (notice != m_loggedNotice) {
    m_loggedNotice = notice;
    qInfo().noquote() << QStringLiteral("Start page community notice: %1")
                             .arg(notice.isEmpty() ? QStringLiteral("none") : logname::text(notice));
  }
  placesChanged();
}

void StartCommunity::openDetails(const QString& ref) {
  CloudCommunity* community = cloud();
  if (community == nullptr) {
    return;
  }
  m_detailsShown = true;
  m_detailsRef = ref;
  m_publicationRead = false;
  m_copying = false;
  m_opening = false;
  m_loggedDetails.clear();
  // The card's title at once; the rest once read.
  for (const community::Card& card : std::as_const(m_cards)) {
    if (card.shortId == ref) {
      m_detailsTitle->setText(card.title);
    }
  }
  m_gallery->hide();
  m_details->show();
  for (QWidget* part : {static_cast<QWidget*>(m_byline), static_cast<QWidget*>(m_description),
                        static_cast<QWidget*>(m_tagsRow), static_cast<QWidget*>(m_license),
                        static_cast<QWidget*>(m_primary), static_cast<QWidget*>(m_open),
                        static_cast<QWidget*>(m_design->parentWidget()), static_cast<QWidget*>(m_web),
                        static_cast<QWidget*>(m_offerLine)}) {
    part->hide();
  }
  for (const QPointer<QLabel>& picture : std::as_const(m_pictures)) {
    if (picture) {
      picture->hide();
      m_pictureRow->removeWidget(picture);
      picture->deleteLater();
    }
  }
  m_pictures.clear();
  setNotice(QString(), {});
  loadMeta();
  const int generation = m_generation;
  community->publication(ref, [this, ref, generation](const community::Publication& publication,
                                                      const QString& error) {
    if (generation != m_generation || !m_detailsShown || ref != m_detailsRef) {
      return;
    }
    if (!error.isEmpty()) {
      setNotice(error, [this, ref] { openDetails(ref); });
      return;
    }
    m_publication = publication;
    m_publicationRead = true;
    showDetails();
  });
  placesChanged();
}

void StartCommunity::showDetails() {
  const community::Publication& p = m_publication;
  m_detailsTitle->setText(p.title);
  QStringList by;
  if (!p.author.isEmpty()) {
    by << tr("By %1").arg(p.author);
  }
  if (!p.category.isEmpty()) {
    by << p.category;
  }
  if (p.designs > 0) {
    by << tr("%n designs", nullptr, p.designs);
  }
  m_byline->setText(by.join(QStringLiteral("  ·  ")));
  m_byline->setVisible(!by.isEmpty());
  m_description->setText(p.description.trimmed());
  m_description->setVisible(!p.description.trimmed().isEmpty());
  fillDetailsTags(p.tags);
  const community::Licence* licence = m_meta.licence(p.licence);
  QString license = tr("License: %1").arg(community::licenceName(m_meta, p.licence));
  if (licence != nullptr && !licence->rule.isEmpty()) {
    license += QStringLiteral(". ") + licence->rule;
  }
  m_license->setText(license);
  m_license->show();
  m_web->setVisible(!p.url.isEmpty());
  // The designs to choose from, where there are several (mitcad#2978).
  m_design->clear();
  for (const QString& path : p.designPaths) {
    m_design->addItem(QFileInfo(path).completeBaseName(), path);
  }
  m_design->setVisible(p.designPaths.size() > 1);
  m_design->parentWidget()->setVisible(p.designPaths.size() > 1);
  // The pictures: the images (else the thumbnail), each fetched once.
  if (m_pictures.isEmpty()) {
    CloudCommunity* community = cloud();
    const int count = std::min(static_cast<int>(p.pictures.size()), kMostPictures);
    for (int i = 0; i < count; ++i) {
      auto* label = new QLabel;
      label->setObjectName(QStringLiteral("startCommunityPicture"));
      label->setFixedSize(kPictureWidth, kPictureHeight);
      label->setAlignment(Qt::AlignCenter);
      label->setPixmap(themeIcon(QStringLiteral("community")).pixmap(uiIconSize(40, 40), QIcon::Disabled));
      m_pictureRow->insertWidget(i, label);
      m_pictures << label;
      if (community != nullptr) {
        const QPointer<QLabel> guard(label);
        const QString ref = p.shortId;
        community->picture(ref, p.pictures.at(i).ord, [this, guard, ref](const QString& path) {
          if (guard == nullptr || path.isEmpty()) {
            return;
          }
          const QPixmap picture(path);
          if (picture.isNull()) {
            return;
          }
          const qreal ratio = guard->devicePixelRatioF();
          QPixmap scaled = picture.scaled(QSize(kPictureWidth, kPictureHeight) * ratio, Qt::KeepAspectRatio,
                                          Qt::SmoothTransformation);
          scaled.setDevicePixelRatio(ratio);
          guard->setPixmap(scaled);
          qInfo().noquote() << QStringLiteral("Start page community picture: %1 (details)").arg(ref);
          placesChanged();
        });
      }
    }
  }
  fillOffer();
}

void StartCommunity::fillOffer() {
  // What the license allows is the gallery's: nothing offered until it is
  // read (loadMeta shows the details again then).
  if (!m_meta.read) {
    m_primary->hide();
    m_offerLine->hide();
    loadMeta();
    return;
  }
  CloudCommunity* community = cloud();
  const bool account = community != nullptr && community->hasAccount();
  m_offer = community::forkOffer(m_publication, m_meta, account);
  m_primary->setVisible(m_offer.offer != community::Offer::NotAllowed);
  m_primary->setEnabled(!m_copying);
  // Copy is the primary button only where the account can copy; else Open
  // is (mitcad#2978).
  const bool copy = m_offer.offer == community::Offer::Copy;
  m_primary->setProminent(copy);
  m_open->setProminent(!copy);
  m_open->setVisible(static_cast<bool>(m_host.openPublication));
  m_open->setEnabled(!m_opening);
  m_open->setText(m_opening ? tr("Opening…") : tr("Open"));
  m_open->updateGeometry();
  if (m_offer.offer == community::Offer::SignIn) {
    m_primary->setText(tr("Sign In…"));
    m_primary->setToolTip(tr("Signs in to MitCad Cloud with an account in your browser"));
  } else {
    m_primary->setText(m_copying ? tr("Copying…") : tr("Copy to My Projects"));
    m_primary->setToolTip(tr("Makes a copy of it in your MitCad Cloud projects and opens it"));
  }
  m_offerLine->setText(m_offer.line);
  m_offerLine->setVisible(!m_offer.line.isEmpty());
  const QString word = m_offer.offer == community::Offer::Copy     ? QStringLiteral("copy")
                       : m_offer.offer == community::Offer::SignIn ? QStringLiteral("sign in")
                                                                   : QStringLiteral("not allowed");
  const QString line = QStringLiteral("Start page community details: %1 %2; license %3; %4")
                           .arg(m_publication.shortId, m_publication.title,
                                community::licenceName(m_meta, m_publication.licence), word);
  if (line != m_loggedDetails) {
    m_loggedDetails = line;
    qInfo().noquote() << line;
  }
  placesChanged();
}

void StartCommunity::primaryClicked() {
  CloudCommunity* community = cloud();
  if (community == nullptr || !m_publicationRead || m_copying) {
    return;
  }
  if (m_offer.offer == community::Offer::SignIn) {
    qInfo().noquote() << QStringLiteral("Start page community: sign in");
    // Once the click is done: the sign-in is a dialog.
    QTimer::singleShot(0, this, [this] {
      if (CloudCommunity* again = cloud()) {
        again->signIn();
      }
    });
    return;
  }
  if (m_offer.offer != community::Offer::Copy) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page community copy: %1").arg(m_publication.shortId);
  m_copying = true;
  setNotice(QString(), {});
  fillOffer();
  const int generation = m_generation;
  const QString ref = m_publication.shortId;
  community->copyToProjects(m_publication, m_offer.licence, [this, generation, ref](const QString& error) {
    if (generation != m_generation) {
      return;
    }
    m_copying = false;
    if (m_detailsShown && ref == m_detailsRef) {
      fillOffer();
    }
    if (!error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Start page community copy failed: %1").arg(logname::text(error));
      setNotice(error, {});
    }
  });
}

void StartCommunity::openClicked() {
  if (!m_publicationRead || m_opening || !m_host.openPublication) {
    return;
  }
  const QString ref = m_publication.shortId;
  const QString design = !m_design->isHidden() ? m_design->currentData().toString() : QString();
  qInfo().noquote() << QStringLiteral("Start page community open: %1").arg(ref);
  m_opening = true;
  setNotice(QString(), {});
  fillOffer();
  const int generation = m_generation;
  const QPointer<StartCommunity> self(this);
  // Once the click is done: opening the design may take the page away.
  QTimer::singleShot(0, this, [this, self, generation, ref, design] {
    if (self == nullptr || !m_host.openPublication) {
      return;
    }
    m_host.openPublication(m_publication, m_offer.licence, design,
                           [self, generation, ref](const QString& error) {
                             if (self == nullptr || generation != self->m_generation) {
                               return;
                             }
                             self->m_opening = false;
                             if (self->m_detailsShown && ref == self->m_detailsRef) {
                               self->fillOffer();
                             }
                             if (!error.isEmpty()) {
                               qInfo().noquote() << QStringLiteral("Start page community open failed: %1")
                                                        .arg(logname::text(error));
                               self->setNotice(error, [self] {
                                 if (self != nullptr) {
                                   self->openClicked();
                                 }
                               });
                             }
                           });
  });
}

void StartCommunity::showGallery() {
  m_detailsShown = false;
  m_detailsRef.clear();
  m_details->hide();
  m_gallery->show();
  setNotice(QString(), {});
  m_loggedDetails.clear();
  layoutCards();
  placesChanged();
  TestSync::singleShot(0, this, [this] { maybeMore(); });
}

void StartCommunity::addPlaces(QStringList* lines) const {
  if (lines == nullptr || !isVisible()) {
    return;
  }
  const auto add = [lines](const QString& name, const QWidget* widget) {
    QPoint at;
    if (placeOf(widget, &at)) {
      lines->append(QStringLiteral("Start page community %1 at %2,%3").arg(name).arg(at.x()).arg(at.y()));
    }
  };
  for (const auto& chip : std::as_const(m_chipButtons)) {
    add(QStringLiteral("chip ") + (chip.second.isEmpty() ? QStringLiteral("All") : chip.second), chip.first);
  }
  for (const auto& chip : std::as_const(m_tagChips)) {
    add(QStringLiteral("tag chip ") + chip.second, chip.first);
  }
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (const auto* card = static_cast<const CommunityCard*>(widget.data())) {
      add(QStringLiteral("card ") + card->card().shortId, card);
      if (!card->isVisible()) {
        continue;
      }
      // Its tags, the ones on the card and the ones behind its "+N" pill
      // (mitcad#2484): "case | electronics; more printable".
      const auto pills = card->tagPills();
      QStringList shown;
      for (const auto& entry : pills.shown) {
        shown << entry.second;
      }
      QString tags = shown.join(QStringLiteral(" | "));
      if (!pills.hidden.isEmpty()) {
        tags += (tags.isEmpty() ? QStringLiteral("more ") : QStringLiteral("; more ")) +
                pills.hidden.join(QStringLiteral(" | "));
      }
      lines->append(QStringLiteral("Start page community card %1 tags: %2")
                        .arg(card->card().shortId, tags.isEmpty() ? QStringLiteral("none") : tags));
      // Its tags' pills in sight, and its "+N" pill.
      const QRegion visible = card->visibleRegion();
      for (const auto& entry : pills.shown) {
        if (visible.contains(entry.first.center())) {
          const QPoint at = card->mapTo(card->window(), entry.first.center());
          lines->append(QStringLiteral("Start page community card %1 tag %2 at %3,%4")
                            .arg(card->card().shortId, entry.second)
                            .arg(at.x())
                            .arg(at.y()));
        }
      }
      if (!pills.more.isEmpty() && visible.contains(pills.more.center())) {
        const QPoint at = card->mapTo(card->window(), pills.more.center());
        lines->append(QStringLiteral("Start page community card %1 more at %2,%3")
                          .arg(card->card().shortId)
                          .arg(at.x())
                          .arg(at.y()));
      }
    }
  }
  for (const auto& button : std::as_const(m_detailsTags)) {
    add(QStringLiteral("details tag ") + button.second, button.first);
  }
  add(QStringLiteral("crumb"), m_crumb);
  add(m_offer.offer == community::Offer::SignIn ? QStringLiteral("sign in") : QStringLiteral("copy"), m_primary);
  add(QStringLiteral("open"), m_open);
  add(QStringLiteral("design"), m_design);
  add(QStringLiteral("web"), m_web);
  add(QStringLiteral("retry"), m_retry);
}

void StartCommunity::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  layoutCards();
}

void StartCommunity::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::ApplicationPaletteChange) {
    for (QWidget* child : findChildren<QWidget*>()) {
      child->update();
    }
  }
}

} // namespace mitcad
