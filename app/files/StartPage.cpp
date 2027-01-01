// SPDX-License-Identifier: MIT
#include "StartPage.hpp"

#include <algorithm>
#include <cstdlib>
#include <utility>

#include <QAbstractButton>
#include <QApplication>
#include <QBrush>
#include <QCheckBox>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QDir>
#include <QDragEnterEvent>
#include <QDragLeaveEvent>
#include <QDragMoveEvent>
#include <QElapsedTimer>
#include <QDropEvent>
#include <QEvent>
#include <QFileInfo>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QIcon>
#include <QJsonArray>
#include <QInputDialog>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMimeData>
#include <QMouseEvent>
#include <QWheelEvent>
#include <QPair>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPixmap>
#include <QPointer>
#include <QRegion>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QProgressBar>
#include <QSplitter>
#include <QStyle>
#include <QStyleOption>
#include <QStylePainter>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QUrl>
#include <QVBoxLayout>
#include <QVersionNumber>
#include <QWheelEvent>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../cloud/CloudConsent.hpp"
#include "../cloud/CloudSpaces.hpp"
#include "../cloud/PublishSuggest.hpp"
#include "../cloud/SpaceData.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/IconSizeStyle.hpp"
#include "../framework/Icons.hpp"
#include "../framework/KeptCallback.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../library/PartStar.hpp"
#include "../projects/FileTypeIcon.hpp"
#include "../projects/PickerNewFolder.hpp"
#include "../projects/ProjectBrowserData.hpp"
#include "../projects/ProjectsReadCache.hpp"
#include "../projects/ProjectsTree.hpp"
#include "../report/ReportCenter.hpp"
#include "RemoteTask.hpp"
#include "StartActivity.hpp"
#include "StartAddCard.hpp"
#include "StartProjectCard.hpp"
#include "StartBackdrop.hpp"
#include "StartCommunity.hpp"
#include "StartGroups.hpp"
#include "StartCardLayout.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The settings key of the compact list's choice.
const QString kCompactKey = QStringLiteral("start/compactList");

constexpr int kRadius = kCardRadius; // every card's (mitcad#1990)
// The rounded backdrop (mitcad#1439): as far from the view's edges as the
// floating cards keep, and as far from a band over the view's bottom as
// they keep from each other; the content keeps kBackdropPadding inside it.
constexpr int kBackdropInset = FloatingLayout::kMargin;
constexpr int kBackdropGap = FloatingLayout::kGap;
constexpr int kBackdropPadding = start::kContentPadding;
// The Cards view's card: files/StartCardLayout (mitcad#2862).
constexpr int kCompactPreviewWidth = 54;
constexpr int kCompactPreviewHeight = 36;
constexpr int kStarSize = start::kCardStarSize;
// The left column's width, a card's and a folder button's least width in
// the right side's grids.
// The groups' rows with a usage at a header's right (mitcad#2336).
constexpr int kRowsWidth = 244;
constexpr int kCardWidth = start::kCardMinWidth;
constexpr int kFolderWidth = 170;
// The project's tree in Tree (mitcad#2093): its width and least height.
constexpr int kTreeWidth = 230;
constexpr int kTreeHeight = 220;
// The folder tree's width, dragged at its edge and kept (local settings).
const QString kTreeWidthKey = QStringLiteral("start/treeWidth");
constexpr int kTreeMinWidth = 160;
constexpr int kTreeMaxWidth = 520;
// The right column (mitcad#2322): the room between Resources and the MitCad
// Cloud card (as between the browser and the column), the body's margin
// under it.
constexpr int kSideGap = 16;
constexpr int kBodyMargin = 8;
// The least height of the designs' list (mitcad#6967), the tree's beside it:
// a longer list scrolls in its own area, and the page itself scrolls only in
// a window lower than the page with a list this high.
constexpr int kListMinHeight = kTreeHeight;
// The room kept above or below a card that the keyboard brings into sight.
constexpr int kListRevealMargin = 10;
// A row of the tree: its folder (relative, "" the project's top) and its
// place key.
constexpr int kTreeFolderRole = Qt::UserRole + 1;
// The room between the breadcrumb, New Folder and the view choices, and
// between the two choices.
constexpr int kPlaceGap = 6;
constexpr int kPlaceChoiceGap = 2;
// The same folder on a folder button and a part of the breadcrumb, where a
// design's card is dropped (mitcad#7379).
constexpr char kDropFolderProperty[] = "startDropFolder";
constexpr int kTreeKeyRole = Qt::UserRole + 2;

QColor roleColor(ColorRole role, const QWidget* widget) { return themeColor(role, widget->palette()); }

// A font of the widget's, `scale` times as large, bold or not.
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

// A label in a larger font, bold.
QLabel* heading(const QString& text, double scale, const QString& name) {
  auto* label = new QLabel(text);
  label->setObjectName(name);
  label->setFont(scaledFont(label, scale, true));
  return label;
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

// A menu label's text without its "…" (the logs' names).
QString plain(const QString& text) {
  QString name = text;
  name.remove(QChar(0x2026));
  name.remove(QLatin1Char('&'));
  return name.trimmed();
}

// A rounded panel in the palette's surface: Recent designs, Resources and
// the footer.
class StartPanel : public QWidget {
public:
  explicit StartPanel(QWidget* parent = nullptr) : QWidget(parent) {}

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(QPen(roleColor(ColorRole::Line, this), 1));
    painter.setBrush(roleColor(ColorRole::Surface, this));
    painter.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), kRadius, kRadius);
  }
};

// Hover repaints a button that paints itself.
bool hoverRepaint(QWidget* widget, QEvent* event) {
  switch (event->type()) {
  case QEvent::HoverEnter:
  case QEvent::HoverLeave:
  case QEvent::FocusIn:
  case QEvent::FocusOut:
    widget->update();
    return true;
  default:
    return false;
  }
}

// A quick action's card (New Design, Open…) or a resource's row
// (User Guide): its icon, title, a line below it and the command's key.
class StartTile : public QAbstractButton {
public:
  enum class Kind { Action, Resource };

  StartTile(Kind kind, const QString& iconName, const QString& title, QWidget* parent = nullptr)
      : QAbstractButton(parent), m_kind(kind), m_icon(iconName) {
    setText(title);
    setAccessibleName(plain(title));
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(kind == Kind::Action ? QSizePolicy::Expanding : QSizePolicy::Preferred, QSizePolicy::Fixed);
  }

  void setLine(const QString& line) {
    m_line = line;
    setAccessibleDescription(line);
    update();
  }
  void setKey(const QString& key) {
    m_key = key;
    update();
  }
  // A resource's row as its title alone (mitcad#5502): where the window is
  // too low for the right column even without the MitCad Cloud card's rows
  // (fitSide), its line is left out and given in its tooltip.
  void setTitleOnly(bool titleOnly) {
    if (m_kind != Kind::Resource || titleOnly == m_titleOnly) {
      return;
    }
    m_titleOnly = titleOnly;
    setToolTip(titleOnly ? m_line : QString());
    updateGeometry();
    update();
  }
  bool titleOnly() const { return m_titleOnly; }

  QSize sizeHint() const override {
    return m_kind == Kind::Action ? QSize(240, 64) : QSize(260, resourceHeight(m_titleOnly));
  }
  QSize minimumSizeHint() const override {
    return m_kind == Kind::Action ? QSize(170, 64) : QSize(200, resourceHeight(m_titleOnly));
  }
  // A resource row's height, with its line or its title alone.
  static constexpr int resourceHeight(bool titleOnly) { return titleOnly ? 32 : 48; }

protected:
  bool event(QEvent* event) override {
    hoverRepaint(this, event);
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    const bool hovered = underMouse() && isEnabled();
    const bool action = m_kind == Kind::Action;
    if (action || hovered || isDown()) {
      const QColor fill = action ? roleColor(ColorRole::Raised, this) : QColor(Qt::transparent);
      painter.setPen(action ? QPen(hasFocus() ? accentColor(palette()) : roleColor(ColorRole::Line, this),
                                   hasFocus() ? 2 : 1)
                            : QPen(Qt::NoPen));
      painter.setBrush(fill);
      painter.drawRoundedRect(box, kRadius, kRadius);
      if (hovered || isDown()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(roleColor(ColorRole::HoverFill, this));
        painter.drawRoundedRect(box, kRadius, kRadius);
      }
    } else if (hasFocus()) {
      painter.setPen(QPen(accentColor(palette()), 1));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(box, kRadius, kRadius);
    }
    const int glyph = action ? 30 : 26;
    const int pad = action ? 14 : 8;
    const QRect iconBox(pad, (height() - glyph) / 2, glyph, glyph);
    themeIcon(m_icon).paint(&painter, iconBox, Qt::AlignCenter, isEnabled() ? QIcon::Normal : QIcon::Disabled);
    const int left = iconBox.right() + (action ? 16 : 12);
    const int room = std::max(10, width() - left - pad);
    const QFont titleFont = scaledFont(this, action ? 1.15 : 1.0, true);
    const QFont lineFont = scaledFont(this, action ? 1.0 : 0.92, false);
    const QFontMetrics titleMetrics(titleFont);
    const QFontMetrics lineMetrics(lineFont);
    // An action's line and its key share one line ("Browse your files ·
    // Ctrl+O"), so that the tile stays low.
    QStringList under;
    for (const QString& part : {m_titleOnly ? QString() : m_line, m_key}) {
      if (!part.isEmpty()) {
        under << part;
      }
    }
    const QStringList shown = action ? QStringList{under.join(QStringLiteral("  ·  "))} : under;
    const int lines = static_cast<int>(std::count_if(shown.begin(), shown.end(), [](const QString& l) { return !l.isEmpty(); }));
    const int total = titleMetrics.height() + lines * (lineMetrics.height() + 2);
    int top = (height() - total) / 2;
    painter.setFont(titleFont);
    painter.setPen(roleColor(ColorRole::Text, this));
    painter.drawText(QRect(left, top, room, titleMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter,
                     titleMetrics.elidedText(text(), Qt::ElideRight, room));
    top += titleMetrics.height() + 2;
    painter.setFont(lineFont);
    painter.setPen(roleColor(ColorRole::TextSecondary, this));
    for (const QString& line : shown) {
      if (line.isEmpty()) {
        continue;
      }
      painter.drawText(QRect(left, top, room, lineMetrics.height()), Qt::AlignLeft | Qt::AlignVCenter,
                       lineMetrics.elidedText(line, Qt::ElideRight, room));
      top += lineMetrics.height() + 2;
    }
  }

private:
  Kind m_kind;
  QString m_icon;
  QString m_line;
  QString m_key;
  bool m_titleOnly = false;
};

// A link: the accent's text, underlined while the mouse is over it.
class StartLink : public QAbstractButton {
public:
  explicit StartLink(const QString& label, QWidget* parent = nullptr) : QAbstractButton(parent) {
    setText(label);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return QSize(metrics.horizontalAdvance(text()) + 8, metrics.height() + 6);
  }

protected:
  bool event(QEvent* event) override {
    hoverRepaint(this, event);
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QFont linkFont = font();
    linkFont.setUnderline(underMouse() || hasFocus());
    painter.setFont(linkFont);
    painter.setPen(accentColor(palette()));
    painter.drawText(rect(), Qt::AlignCenter, text());
  }
};

// An icon of app/icons at a size, drawn for the palette when it is painted
// (the cloud card's header and rows).
class StartGlyph : public QWidget {
public:
  StartGlyph(const QString& iconName, int size, QWidget* parent = nullptr) : QWidget(parent), m_icon(iconName) {
    setFixedSize(uiIconSize(size, size));
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    themeIcon(m_icon).paint(&painter, rect(), Qt::AlignCenter);
  }

private:
  QString m_icon;
};

// A state in a card's header: the success dot and its word ("On"), never
// the color alone (UI conventions, Colors).
class StartStateMark : public QWidget {
public:
  explicit StartStateMark(const QString& word, QWidget* parent = nullptr) : QWidget(parent), m_word(word) {
    setFont(scaledFont(this, 0.85, false));
    setAccessibleName(word);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(font());
    return QSize(kDot + 4 + metrics.horizontalAdvance(m_word), metrics.height());
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(roleColor(ColorRole::SuccessBadge, this));
    painter.drawEllipse(QRectF(0, (height() - kDot) / 2.0, kDot, kDot));
    painter.setPen(roleColor(ColorRole::SuccessText, this));
    painter.drawText(QRect(kDot + 4, 0, width() - kDot - 4, height()), Qt::AlignLeft | Qt::AlignVCenter, m_word);
  }

private:
  static constexpr int kDot = 8;
  QString m_word;
};

// The drop area under the recent designs: a dashed outline, the accent's
// while a file that MitCad opens is dragged over the page.
class StartDropArea : public QWidget {
public:
  explicit StartDropArea(QWidget* parent = nullptr) : QWidget(parent) {
    setMinimumHeight(40);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  void setActive(bool active) {
    if (active != m_active) {
      m_active = active;
      update();
    }
  }

  QSize sizeHint() const override { return QSize(400, 40); }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    QPen pen(m_active ? roleColor(ColorRole::DropAllowed, this) : roleColor(ColorRole::Line, this),
             m_active ? 2 : 1, Qt::DashLine);
    painter.setPen(pen);
    painter.setBrush(m_active ? roleColor(ColorRole::HoverFill, this) : QColor(Qt::transparent));
    painter.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), kRadius, kRadius);
    const QString label = QCoreApplication::translate("StartPage", "Drop a CAD file here to open it");
    const QFontMetrics metrics(font());
    const int glyph = 18;
    const int labelWidth = metrics.horizontalAdvance(label);
    const int left = (width() - glyph - 10 - labelWidth) / 2;
    themeIcon(QStringLiteral("import")).paint(&painter, QRect(left, (height() - glyph) / 2, glyph, glyph));
    painter.setPen(roleColor(ColorRole::TextSecondary, this));
    painter.drawText(QRect(left + glyph + 10, 0, labelWidth + 4, height()), Qt::AlignLeft | Qt::AlignVCenter, label);
  }

private:
  bool m_active = false;
};

// A design card's tags field (mitcad#2387): Enter keeps, Escape gives up,
// never the window's shortcuts.
class TagsLine : public QLineEdit {
public:
  std::function<void()> enter;
  std::function<void()> escape;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    return QLineEdit::event(event);
  }
  void keyPressEvent(QKeyEvent* event) override {
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) && enter) {
      event->accept();
      enter();
      return;
    }
    if (event->key() == Qt::Key_Escape && escape) {
      event->accept();
      escape();
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
};

// The pin of a design that was at `card` follows it to `now` (absolute).
void movePin(const start::Card& card, const QString& now) {
  if (card.pinned) {
    recent::setPinned(card.path, false);
    recent::setPinned(now, true);
  }
}

// The missing file's warning on its card.
QString missingText() { return QCoreApplication::translate("StartPage", "Missing: the file is not there"); }

// What another file's card does (mitcad#7844), in the Projects panel's words.
QString opensOutsideText() { return QCoreApplication::translate("StartPage", "Opens with the system's app"); }

// A design's card (start::Card): its name (without the suffix its type
// shows) across the top with the star that pins it at the right end, below
// them its preview, type, folder (a project's design: its project and
// folders) and when it was opened or changed (files/StartCardLayout,
// mitcad#2862); in the compact list a row of the same. A missing file says
// so and has Remove, each in a place of its own. A MitCad Cloud design's
// tags (mitcad#2387) follow its type as small chips (in the compact row
// after the type), and Tags… edits them in place on the card. The page keeps
// its cards while one is held down (StartPage::listHeld, HeldRows). Another
// file of a project (mitcad#7844) has the system's icon of its type in the
// preview's place, its whole name with its extension, its type on a quiet
// pill, and no star.
class RecentCard : public QAbstractButton {
public:
  RecentCard(const start::Card& design, bool compact, std::function<void()> star,
             KeptCallback<void(const QPoint&)> menu, std::function<void()> remove, QWidget* parent = nullptr)
      : QAbstractButton(parent), m_design(design), m_compact(compact), m_star(std::move(star)),
        m_menu(std::move(menu)) {
    setText(design.name);
    setAccessibleName(design.name);
    setAccessibleDescription(design.location);
    setToolTip(QDir::toNativeSeparators(design.path));
    setAttribute(Qt::WA_Hover);
    setCursor(design.missing ? Qt::ArrowCursor : Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    if (otherFile()) {
      m_typeIcon = fileTypeIcon(QFileInfo(design.path));
      setAccessibleDescription(QStringLiteral("%1, %2").arg(design.location, opensOutsideText()));
      setToolTip(QDir::toNativeSeparators(design.path) + QLatin1Char('\n') + opensOutsideText());
    }
    if (!design.preview.isEmpty()) {
      m_preview = QPixmap(design.preview);
    }
    // Every card has it, hidden unless the file is missing: its size sets
    // the height that every card of the Cards view shares.
    m_remove = new QToolButton(this);
    m_remove->setObjectName(QStringLiteral("startPageRemove"));
    m_remove->setText(QCoreApplication::translate("StartPage", "Remove"));
    m_remove->setToolTip(QCoreApplication::translate("StartPage", "Takes the missing file off the list"));
    m_remove->setAutoRaise(false);
    if (design.missing) {
      connect(m_remove, &QToolButton::clicked, this, [run = std::move(remove)] { run(); });
    } else {
      m_remove->hide();
    }
  }

  const start::Card& design() const { return m_design; }
  // Another file of the project, not a design.
  bool otherFile() const { return m_design.kind == start::Card::Kind::File; }
  // Its picture for the log, as a design's preview is told there.
  QString typeIconText() const {
    return m_typeIcon.isNull() ? QStringLiteral("no type icon") : QStringLiteral("type icon");
  }
  QAbstractButton* removeButton() const { return m_design.missing ? m_remove : nullptr; }
  // Whether the card, its star or its Remove is pressed and not let go yet.
  // The star's press is the card's own: the card is not down then.
  bool held() const {
    return HeldRows::down(this) || (m_starPressed && isVisible()) || HeldRows::down(removeButton());
  }
  // The design's tags in MitCad Cloud (none for other designs).
  const QStringList& tags() const { return m_tags; }
  void setTags(const QStringList& tags) {
    m_tags = tags;
    setAccessibleDescription(tags.isEmpty() ? m_design.location
                                            : QStringLiteral("%1, %2").arg(m_design.location, tags.join(QStringLiteral(", "))));
    update();
  }
  // The tags field while the tags are edited in place, else nullptr.
  QWidget* tagsField() const { return m_tagsField != nullptr && m_tagsField->isVisible() ? m_tagsField : nullptr; }
  // Tags… : the field over the tags' row, the tags as one line; `save` gets
  // the line on Enter, `closed` is told when Escape gives up.
  void editTags(std::function<void(const QString&)> save, std::function<void()> closed) {
    if (m_tagsField == nullptr) {
      m_tagsField = new TagsLine;
      m_tagsField->setParent(this);
      m_tagsField->setObjectName(QStringLiteral("startPageCardTagsField"));
      m_tagsField->setAccessibleName(QCoreApplication::translate("StartPage", "Tags"));
      m_tagsField->setPlaceholderText(QCoreApplication::translate("StartPage", "Tags, separated by commas"));
    }
    m_tagsField->enter = [this, save = std::move(save)] {
      m_tagsField->setEnabled(false);
      save(m_tagsField->text());
    };
    m_tagsField->escape = [this, closed = std::move(closed)] {
      closeTags();
      closed();
    };
    m_tagsField->setText(spaces::tagsText(m_tags));
    m_tagsField->setToolTip(QCoreApplication::translate(
        "StartPage", "Words others find the design by, separated by commas: lower case, spaces become hyphens, at most 12"));
    m_tagsField->setEnabled(true);
    placeTagsField();
    m_tagsField->show();
    m_tagsField->setFocus(Qt::OtherFocusReason);
    m_tagsField->end(false);
  }
  void closeTags() {
    if (m_tagsField != nullptr) {
      m_tagsField->hide();
    }
    setFocus(Qt::OtherFocusReason);
  }
  // A refusal: the field again, the reason on it.
  void tagsRefused(const QString& error) {
    if (m_tagsField != nullptr) {
      m_tagsField->setEnabled(true);
      m_tagsField->setToolTip(error);
      m_tagsField->setFocus(Qt::OtherFocusReason);
    }
  }
  // The preview and the time found on this computer later (findLocally).
  void setFound(const start::Card& found) {
    if (found.preview != m_design.preview && !found.preview.isEmpty()) {
      m_preview = QPixmap(found.preview);
    }
    m_design.preview = found.preview;
    m_design.when = found.when;
    update();
  }
  // The star's place in the card.
  QRect starRect() const {
    return m_compact ? QRect(width() - kStarSize - 12, (height() - kStarSize) / 2, kStarSize, kStarSize)
                     : cardParts().star;
  }
  // Where a press pins the design rather than opening it; nowhere on another
  // file's card.
  QRect starHitRect() const {
    if (otherFile()) {
      return QRect();
    }
    return m_compact ? starRect().adjusted(-4, -4, 4, 4) : cardParts().starHit;
  }

  QSize sizeHint() const override { return m_compact ? QSize(360, 48) : QSize(380, start::cardHeight(metrics())); }
  QSize minimumSizeHint() const override {
    return m_compact ? QSize(240, 48) : QSize(start::kCardMinWidth, start::cardHeight(metrics()));
  }

protected:
  QFont cardNameFont() const { return scaledFont(this, m_compact ? 1.0 : 1.08, true); }
  QFont cardSmallFont() const { return scaledFont(this, 0.92, false); }
  start::CardMetrics metrics() const {
    return start::CardMetrics{QFontMetrics(cardNameFont()), QFontMetrics(cardSmallFont()), missingText(),
                              m_remove->sizeHint()};
  }
  // The Cards view's places of the card's parts.
  start::CardLayout cardParts() const { return start::cardLayout(width(), height(), metrics(), m_design.missing); }

  bool event(QEvent* event) override {
    hoverRepaint(this, event);
    // Another font or style: another height (cardHeight).
    if (event->type() == QEvent::FontChange || event->type() == QEvent::StyleChange) {
      updateGeometry();
    }
    // Enter is the card's (it opens the design), never a shortcut's.
    if (event->type() == QEvent::ShortcutOverride) {
      const auto* key = static_cast<QKeyEvent*>(event);
      if ((key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) &&
          (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
        event->accept();
        return true;
      }
    }
    return QAbstractButton::event(event);
  }

  void resizeEvent(QResizeEvent* event) override {
    QAbstractButton::resizeEvent(event);
    placeTagsField();
    if (!m_design.missing) {
      return;
    }
    if (m_compact) {
      const QSize hint = m_remove->sizeHint();
      m_remove->setGeometry(
          QRect(QPoint(starRect().left() - 12 - hint.width(), (height() - hint.height()) / 2), hint));
    } else {
      // Below the missing file's icon, clear of the location (mitcad#2862).
      m_remove->setGeometry(cardParts().remove);
    }
  }

  void mousePressEvent(QMouseEvent* event) override {
    if (event->button() == Qt::LeftButton && starHitRect().contains(event->position().toPoint())) {
      m_starPressed = true;
      event->accept();
      return;
    }
    QAbstractButton::mousePressEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (m_starPressed) {
      m_starPressed = false;
      event->accept();
      emit QAbstractButton::released(); // as Qt's own release says it (HeldRows)
      if (event->button() == Qt::LeftButton && starHitRect().contains(event->position().toPoint())) {
        m_star();
      }
      return;
    }
    QAbstractButton::mouseReleaseEvent(event);
  }

  // A double-click is one choice: its first click has opened the design (or
  // pinned it), and the second press makes no second click. The second
  // click came while the first one's open was still creating its window,
  // before the design counted as open, so the design opened in two tabs
  // (mitcad#5993, the Start page's double-click at the driver's default tick).
  void mouseDoubleClickEvent(QMouseEvent* event) override {
    if (event->button() == Qt::LeftButton) {
      event->accept();
      return;
    }
    QAbstractButton::mouseDoubleClickEvent(event);
  }

  void contextMenuEvent(QContextMenuEvent* event) override {
    event->accept();
    // The card can go while the menu is open (KeptCallback): nothing of it
    // is used after this.
    m_menu(event->globalPos());
  }

  // Enter opens the design, as a click does (Space too, as any button).
  void keyPressEvent(QKeyEvent* event) override {
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) &&
        (event->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
      event->accept();
      click();
      return;
    }
    QAbstractButton::keyPressEvent(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    const bool hovered = underMouse() && !m_design.missing;
    painter.setPen(QPen(hasFocus() ? accentColor(palette()) : roleColor(ColorRole::Line, this), hasFocus() ? 2 : 1));
    painter.setBrush(roleColor(ColorRole::Raised, this));
    painter.drawRoundedRect(box, kRadius, kRadius);
    if (hovered || isDown()) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(roleColor(ColorRole::HoverFill, this));
      painter.drawRoundedRect(box, kRadius, kRadius);
    }
    // The Cards view's places (unused in the compact list).
    const start::CardLayout parts = m_compact ? start::CardLayout() : cardParts();
    // The preview, or the design's icon on a quiet box.
    const QRect picture = m_compact ? QRect(10, (height() - kCompactPreviewHeight) / 2, kCompactPreviewWidth,
                                            kCompactPreviewHeight)
                                    : parts.picture;
    painter.setPen(Qt::NoPen);
    painter.setBrush(roleColor(ColorRole::Surface, this));
    painter.drawRoundedRect(QRectF(picture), kControlRadius, kControlRadius);
    if (!m_preview.isNull()) {
      const QPixmap scaled =
          m_preview.scaled(picture.size() * devicePixelRatioF(), Qt::KeepAspectRatio, Qt::SmoothTransformation);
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
    } else if (otherFile()) {
      const int glyph = std::min(m_compact ? 24 : 48, picture.height());
      m_typeIcon.paint(&painter, QRect(picture.center().x() - glyph / 2, picture.center().y() - glyph / 2, glyph, glyph));
    } else {
      const int glyph = std::min(m_compact ? 22 : 40, picture.height());
      themeIcon(m_design.missing ? QStringLiteral("warning") : QStringLiteral("design"))
          .paint(&painter, QRect(picture.center().x() - glyph / 2, picture.center().y() - glyph / 2, glyph, glyph),
                 Qt::AlignCenter, m_design.missing ? QIcon::Normal : QIcon::Disabled);
    }
    // The star.
    if (!otherFile()) {
      paintPartStar(&painter, QRectF(starRect()), m_design.pinned, roleColor(ColorRole::TextSecondary, this));
    }
    // Another file's extension says what it is: a long name loses its middle.
    const Qt::TextElideMode nameElide = otherFile() ? Qt::ElideMiddle : Qt::ElideRight;

    const QFont nameFont = cardNameFont();
    const QFont smallFont = cardSmallFont();
    const QFontMetrics nameMetrics(nameFont);
    const QFontMetrics smallMetrics(smallFont);
    const QString missing = missingText();
    const QString opened = recent::openedText(m_design.when);
    if (m_compact) {
      const int left = picture.right() + 14;
      const int right = starRect().left() - 8 - (m_design.missing ? m_remove->width() + 12 : 0);
      const int room = std::max(10, right - left);
      // name · type · folder · when, on one line, then nothing.
      painter.setFont(nameFont);
      painter.setPen(roleColor(m_design.missing ? ColorRole::TextSecondary : ColorRole::Text, this));
      const int nameWidth = std::min(nameMetrics.horizontalAdvance(m_design.name), room * 2 / 5);
      painter.drawText(QRect(left, 0, nameWidth, height()), Qt::AlignLeft | Qt::AlignVCenter,
                       nameMetrics.elidedText(m_design.name, nameElide, nameWidth));
      painter.setFont(smallFont);
      const QString kind =
          m_tags.isEmpty() ? m_design.type
                           : QStringLiteral("%1  ·  %2").arg(m_design.type, m_tags.join(QStringLiteral(", ")));
      const QString rest = m_design.missing
                               ? missing
                               : QStringLiteral("%1  ·  %2  ·  %3").arg(kind, m_design.location, opened);
      painter.setPen(roleColor(m_design.missing ? ColorRole::WarningText : ColorRole::TextSecondary, this));
      const int restLeft = left + nameWidth + 14;
      painter.drawText(QRect(restLeft, 0, std::max(10, right - restLeft), height()), Qt::AlignLeft | Qt::AlignVCenter,
                       smallMetrics.elidedText(rest, Qt::ElideRight, std::max(10, right - restLeft)));
      return;
    }
    // The name across the top, a design's without the suffix the type pill
    // shows.
    painter.setFont(nameFont);
    painter.setPen(roleColor(m_design.missing ? ColorRole::TextSecondary : ColorRole::Text, this));
    const QString title = otherFile() ? m_design.name : start::cardTitle(m_design.name, m_design.type);
    painter.drawText(parts.name, Qt::AlignLeft | Qt::AlignVCenter,
                     nameMetrics.elidedText(title, nameElide, parts.name.width()));
    // The type on a pill in the accent's tint, another file's in the tags'
    // quiet one.
    painter.setFont(smallFont);
    const int pillWidth = std::min(smallMetrics.horizontalAdvance(m_design.type) + 14, parts.type.width());
    const QRectF pill(parts.type.left(), parts.type.top(), pillWidth, parts.type.height());
    QColor tint = accentColor(palette());
    tint.setAlpha(isDarkPalette(palette()) ? 70 : 38);
    painter.setPen(Qt::NoPen);
    painter.setBrush(otherFile() ? roleColor(ColorRole::HoverFill, this) : tint);
    painter.drawRoundedRect(pill, pill.height() / 2, pill.height() / 2);
    painter.setPen(roleColor(ColorRole::Text, this));
    painter.drawText(pill, Qt::AlignCenter, smallMetrics.elidedText(m_design.type, Qt::ElideRight, pillWidth - 8));
    // The tags as quiet chips after it in the type's row, as many as fit.
    qreal chipLeft = pill.right() + 6;
    for (const QString& tag : std::as_const(m_tags)) {
      const qreal chipWidth = smallMetrics.horizontalAdvance(tag) + 14;
      if (chipLeft + chipWidth > parts.type.right() + 1) {
        break;
      }
      const QRectF chip(chipLeft, pill.top(), chipWidth, pill.height());
      painter.setPen(Qt::NoPen);
      painter.setBrush(roleColor(ColorRole::HoverFill, this));
      painter.drawRoundedRect(chip, chip.height() / 2, chip.height() / 2);
      painter.setPen(roleColor(ColorRole::TextSecondary, this));
      painter.drawText(chip, Qt::AlignCenter, tag);
      chipLeft += chipWidth + 4;
    }
    if (m_design.missing) {
      // Every line of the warning, in its own rectangle.
      painter.setPen(roleColor(ColorRole::WarningText, this));
      themeIcon(QStringLiteral("warning")).paint(&painter, parts.warningIcon);
      painter.drawText(parts.warning, static_cast<int>(Qt::AlignLeft | Qt::AlignTop) | parts.warningFlags, missing);
    }
    painter.setPen(roleColor(ColorRole::TextSecondary, this));
    themeIcon(QStringLiteral("folder")).paint(&painter, parts.folderIcon);
    painter.drawText(parts.location, Qt::AlignLeft | Qt::AlignVCenter,
                     smallMetrics.elidedText(m_design.location, Qt::ElideMiddle, parts.location.width()));
    if (!opened.isEmpty() && !m_design.missing) {
      themeIcon(QStringLiteral("version-history")).paint(&painter, parts.openedIcon);
      painter.drawText(parts.opened, Qt::AlignLeft | Qt::AlignVCenter,
                       smallMetrics.elidedText(opened, Qt::ElideRight, parts.opened.width()));
    }
  }

private:
  // The tags field over the type's row (in the compact row, over its text).
  void placeTagsField() {
    if (m_tagsField == nullptr) {
      return;
    }
    const int high = m_tagsField->sizeHint().height();
    if (!m_compact) {
      // Over the type's row of the Cards view (files/StartCardLayout).
      const QRect row = cardParts().type;
      m_tagsField->setGeometry(
          QRect(row.left(), row.center().y() - high / 2, std::max(60, row.width()), high));
      return;
    }
    const int left = 10 + kCompactPreviewWidth + 14;
    const int right = starRect().left() - 8;
    m_tagsField->setGeometry(QRect(left, (height() - high) / 2, std::max(60, right - left), high));
  }

  start::Card m_design;
  bool m_compact;
  QPixmap m_preview;
  QIcon m_typeIcon; // another file's
  std::function<void()> m_star;
  KeptCallback<void(const QPoint&)> m_menu;
  QToolButton* m_remove = nullptr;
  bool m_starPressed = false;
  QStringList m_tags;
  TagsLine* m_tagsField = nullptr;
};

// A row of the browser's left column (mitcad#1301): Recent, Pinned, a
// project with its state icon, Add project. The row shown is highlighted
// in the accent's tint.
class StartNavRow : public QAbstractButton {
public:
  StartNavRow(const QString& iconName, const QString& title, QWidget* parent = nullptr)
      : QAbstractButton(parent), m_icon(iconName) {
    setText(title);
    setAccessibleName(title);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  void setIconName(const QString& iconName) {
    m_icon = iconName;
    update();
  }

  QSize sizeHint() const override { return QSize(kRowsWidth, 34); }
  QSize minimumSizeHint() const override { return QSize(120, 34); }

protected:
  bool event(QEvent* event) override {
    hoverRepaint(this, event);
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    painter.setPen(Qt::NoPen);
    if (isChecked()) {
      QColor tint = accentColor(palette());
      tint.setAlpha(isDarkPalette(palette()) ? 80 : 46);
      painter.setBrush(tint);
      painter.drawRoundedRect(box, kControlRadius, kControlRadius);
    }
    if ((underMouse() && isEnabled()) || isDown()) {
      painter.setBrush(roleColor(ColorRole::HoverFill, this));
      painter.drawRoundedRect(box, kControlRadius, kControlRadius);
    }
    if (hasFocus()) {
      painter.setPen(QPen(accentColor(palette()), 1));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(box, kControlRadius, kControlRadius);
    }
    const int glyph = 18;
    const QRect iconBox(10, (height() - glyph) / 2, glyph, glyph);
    if (m_icon == QLatin1String("star")) {
      // Pinned: the cards' own star, filled (no theme icon of it).
      paintPartStar(&painter, QRectF(iconBox).adjusted(1, 1, -1, -1), true, roleColor(ColorRole::TextSecondary, this));
    } else {
      themeIcon(m_icon).paint(&painter, iconBox, Qt::AlignCenter, isEnabled() ? QIcon::Normal : QIcon::Disabled);
    }
    const int left = iconBox.right() + 10;
    const int room = std::max(10, width() - left - 8);
    const QFont rowFont = scaledFont(this, 1.0, isChecked());
    painter.setFont(rowFont);
    painter.setPen(roleColor(ColorRole::Text, this));
    painter.drawText(QRect(left, 0, room, height()), Qt::AlignLeft | Qt::AlignVCenter,
                     QFontMetrics(rowFont).elidedText(text(), Qt::ElideMiddle, room));
  }

private:
  QString m_icon;
};

// The removal of a layout's items and widgets (the breadcrumb's, before it
// is built again).
void clearLayout(QLayout* layout) {
  while (QLayoutItem* item = layout->takeAt(0)) {
    if (QWidget* widget = item->widget()) {
      widget->hide();
      widget->deleteLater();
    }
    delete item;
  }
}

// The tree of a project's folders (mitcad#2093), whose Enter a function
// may take first (it goes into the folder's cards).
class StartTree : public QTreeWidget {
public:
  std::function<bool(QKeyEvent*)> keys;

protected:
  // The arrow keys and Enter are the tree's, never the window's
  // single-key shortcuts.
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride) {
      auto* key = static_cast<QKeyEvent*>(event);
      if ((key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
        switch (key->key()) {
        case Qt::Key_Left:
        case Qt::Key_Right:
        case Qt::Key_Up:
        case Qt::Key_Down:
        case Qt::Key_Home:
        case Qt::Key_End:
        case Qt::Key_Return:
        case Qt::Key_Enter:
          event->accept();
          return true;
        default:
          break;
        }
      }
    }
    return QTreeWidget::event(event);
  }

  void keyPressEvent(QKeyEvent* event) override {
    if (keys && keys(event)) {
      event->accept();
      return;
    }
    QTreeWidget::keyPressEvent(event);
  }
};

// The designs' list beside the folder tree (mitcad#6967): the designs scroll
// in the browser's panel while the rest of the page stays where it is. See
// through on the panel's rounded surface, its scroll bar without a track as
// a card's is. It asks for the content's height up to kListMinHeight and for
// one column of cards: a narrower list has fewer columns (layoutGrids).
class ListScroll : public QScrollArea {
public:
  explicit ListScroll(QWidget* content) {
    setObjectName(QStringLiteral("startPageListScroll"));
    setProperty(kCardMaterialProperty, true);
    setFrameShape(QFrame::NoFrame);
    setWidgetResizable(true);
    // The keyboard is the cards': no stop on the area itself.
    setFocusPolicy(Qt::NoFocus);
    setWidget(content);
    // After setWidget, which fills the content's background.
    setAutoFillBackground(false);
    viewport()->setAutoFillBackground(false);
    content->setAutoFillBackground(false);
    // The scroll bar came or went: another least width.
    connect(verticalScrollBar(), &QScrollBar::rangeChanged, this, [this] { updateGeometry(); });
  }

  QSize minimumSizeHint() const override {
    const QSize content = widget() != nullptr ? widget()->minimumSizeHint() : QSize(0, 0);
    const QScrollBar* bar = verticalScrollBar();
    const bool takesRoom =
        bar->isVisibleTo(this) && style()->styleHint(QStyle::SH_ScrollBar_Transient, nullptr, bar) == 0;
    return QSize(std::clamp(content.width(), 0, kCardWidth) + (takesRoom ? bar->sizeHint().width() : 0),
                 std::clamp(content.height(), 0, kListMinHeight));
  }

protected:
  // The content's own least size changed: the area's with it.
  bool viewportEvent(QEvent* event) override {
    if (event->type() == QEvent::LayoutRequest) {
      updateGeometry();
    }
    return QScrollArea::viewportEvent(event);
  }

  // What changed while the page was hidden asked for no new layout.
  void showEvent(QShowEvent* event) override {
    QScrollArea::showEvent(event);
    updateGeometry();
  }

  // The wheel over a list that scrolls is the list's, at its ends too: the
  // page behind it does not go on scrolling. Sideways, and over a list that
  // fits, it is the page's.
  void wheelEvent(QWheelEvent* event) override {
    QScrollArea::wheelEvent(event);
    const QPoint turn = event->angleDelta();
    if (std::abs(turn.y()) >= std::abs(turn.x()) && verticalScrollBar()->maximum() > verticalScrollBar()->minimum()) {
      event->accept();
    }
  }
};

// A part of a project's path. Where the row is too narrow for the whole path,
// each part gives way down to a few letters, its name elided in the middle
// (its tooltip has the whole path): the choices at the row's end stay in
// reach (mitcad#7844).
class PlaceCrumb : public QToolButton {
public:
  PlaceCrumb() { setSizePolicy(QSizePolicy::Maximum, QSizePolicy::Fixed); }

  QSize minimumSizeHint() const override {
    const QSize whole = sizeHint();
    const int name = nameWidth();
    return QSize(whole.width() - name + std::min(name, 6 * fontMetrics().averageCharWidth()), whole.height());
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QStyleOptionToolButton option;
    initStyleOption(&option);
    const int room = width() - (sizeHint().width() - nameWidth());
    option.text = fontMetrics().elidedText(text(), Qt::ElideMiddle, std::max(0, room));
    QStylePainter(this).drawComplexControl(QStyle::CC_ToolButton, option);
  }

private:
  int nameWidth() const { return fontMetrics().horizontalAdvance(text()); }
};

// Tree or Cards at the end of a project's path (mitcad#7844): its icon with
// its name, or the icon alone where the row has no room for both names
// (StartPage::fitPlaceRow). It asks for no more than the icon's width at
// least, so that the row can get narrower than the names.
class PlaceChoice : public QToolButton {
public:
  explicit PlaceChoice(const QString& name) {
    setText(name);
    setToolButtonStyle(Qt::ToolButtonIconOnly);
    setSizePolicy(QSizePolicy::Maximum, QSizePolicy::Fixed);
  }

  bool named() const { return toolButtonStyle() == Qt::ToolButtonTextBesideIcon; }
  void setNamed(bool named) { setToolButtonStyle(named ? Qt::ToolButtonTextBesideIcon : Qt::ToolButtonIconOnly); }
  int namedWidth() const { return widthAs(Qt::ToolButtonTextBesideIcon); }
  QSize minimumSizeHint() const override { return QSize(widthAs(Qt::ToolButtonIconOnly), sizeHint().height()); }

private:
  // The width QToolButton::sizeHint has with that style, whichever is shown.
  int widthAs(Qt::ToolButtonStyle shown) const {
    QStyleOptionToolButton option;
    initStyleOption(&option);
    option.toolButtonStyle = shown;
    QSize content = option.iconSize;
    if (shown == Qt::ToolButtonTextBesideIcon) {
      const QSize words = fontMetrics().size(Qt::TextShowMnemonic, text());
      content.rwidth() += 4 + words.width() + 2 * fontMetrics().horizontalAdvance(QLatin1Char(' '));
      content.setHeight(std::max(content.height(), words.height()));
    }
    option.rect.setSize(content);
    return style()->sizeFromContents(QStyle::CT_ToolButton, &option, content, this).width();
  }
};

// The row of a project's path: `fit` after each new width and each change of
// what stands in it.
class PlaceRow : public QWidget {
public:
  explicit PlaceRow(std::function<void()> fit) : m_fit(std::move(fit)) {}

protected:
  bool event(QEvent* event) override {
    const QEvent::Type type = event->type();
    const bool handled = QWidget::event(event);
    if (type == QEvent::Resize || type == QEvent::LayoutRequest) {
      m_fit();
    }
    return handled;
  }

private:
  std::function<void()> m_fit;
};

// One of a group of exclusive icon buttons.
void setUpChoice(QToolButton* button, const QString& icon, const QString& tooltip, const QString& name) {
  button->setObjectName(name);
  button->setIcon(themeIcon(icon));
  button->setIconSize(uiIconSize(18, 18));
  button->setToolTip(tooltip);
  button->setAccessibleName(tooltip);
  button->setCheckable(true);
  button->setAutoExclusive(true);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::StrongFocus);
}

QToolButton* iconChoice(const QString& icon, const QString& tooltip, const QString& name) {
  auto* button = new QToolButton;
  setUpChoice(button, icon, tooltip, name);
  return button;
}

PlaceChoice* placeChoice(const QString& label, const QString& icon, const QString& tooltip, const QString& name) {
  auto* button = new PlaceChoice(label);
  setUpChoice(button, icon, tooltip, name);
  button->setAccessibleName(label);
  button->setAccessibleDescription(tooltip);
  return button;
}

} // namespace

StartPage::StartPage(OcctViewer* viewer, Host host)
    : QWidget(viewer), m_viewer(viewer), m_host(std::move(host)), m_held(this, [this] { rebuildList(); }) {
  setObjectName(QStringLiteral("startPage"));
  setAcceptDrops(true);
  setFocusPolicy(Qt::StrongFocus);
  // The view's background around the rounded backdrop (paintEvent) follows
  // the view's when it turns light or dark.
  connect(viewer, &OcctViewer::backgroundToneChanged, this, qOverload<>(&QWidget::update));
  // It paints every pixel of itself (paintEvent), but it does not tell Qt
  // so (no Qt::WA_OpaquePaintEvent, mitcad#4349): in the Floating layout it
  // covers the whole window, and a window whose opaque widgets cover all of
  // it and which holds the view's texture is cleared as a whole when it is
  // repainted as a whole (native Wayland's title bar buttons ask for that on
  // hover) while its opaque widgets are not painted again: the page went
  // blank over the view. Not opaque, it is painted again with the window
  // (PaintWatch::opaqueCover).
  m_compact = QSettings().value(kCompactKey, false).toBool();
  m_row = start::loadRow();
  m_view = start::loadView();

  m_column = new QVBoxLayout(this);
  m_column->setSpacing(12);
  m_scroll = new QScrollArea;
  m_scroll->setObjectName(QStringLiteral("startPageScroll"));
  m_scroll->setFrameShape(QFrame::NoFrame);
  m_scroll->setWidgetResizable(true);
  // A window narrower than the content scrolls sideways: no control is
  // cut off out of reach.
  m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
  auto* content = new QWidget;
  content->setObjectName(QStringLiteral("startPageContent"));
  m_scroll->setWidget(content);
  // The backdrop's rounded surface shows through the scroll area: no page
  // of its own, whose square corners would show inside the backdrop's
  // rounded ones (mitcad#1990). After setWidget, which fills the content's
  // background.
  m_scroll->setAutoFillBackground(false);
  m_scroll->viewport()->setAutoFillBackground(false);
  content->setAutoFillBackground(false);
  auto* centred = new QHBoxLayout(content);
  centred->setContentsMargins(0, 0, 0, 0);
  auto* body = new QWidget;
  // Wide screens are used: the content grows to 1720 px before it is
  // centred, so that the cards' grid gets more columns.
  body->setMaximumWidth(1720);
  centred->addStretch(1);
  centred->addWidget(body, 100);
  centred->addStretch(1);
  auto* column = new QVBoxLayout(body);
  column->setContentsMargins(kBodyMargin, kBodyMargin, kBodyMargin, kBodyMargin);
  column->setSpacing(18);

  // The welcome and What's New in X.Y.
  auto* header = new QHBoxLayout;
  auto* titles = new QVBoxLayout;
  titles->setSpacing(2);
  titles->addWidget(heading(tr("Welcome to MitCad"), 1.9, QStringLiteral("startPageTitle")));
  auto* subtitle = new QLabel(tr("Create a design or pick up where you left off."));
  subtitle->setObjectName(QStringLiteral("startPageSubtitle"));
  subtitle->setFont(scaledFont(subtitle, 1.1, false));
  setRoleStyleSheet(subtitle, ColorRole::TextSecondary);
  titles->addWidget(subtitle);
  header->addLayout(titles, 1);
  const QVersionNumber version = QVersionNumber::fromString(m_host.version);
  const QString release = version.segmentCount() >= 2
                              ? QStringLiteral("%1.%2").arg(version.majorVersion()).arg(version.minorVersion())
                              : m_host.version;
  m_whatsNew = new StartLink(tr("What's New in %1").arg(release));
  m_whatsNew->setObjectName(QStringLiteral("startPageWhatsNew"));
  m_whatsNew->setToolTip(tr("Opens this version's release page in the web browser"));
  connect(m_whatsNew, &QAbstractButton::clicked, this,
          [this] { choose(QStringLiteral("What's New"), [this] { m_host.openUrl(m_host.releaseUrl); }); });
  header->addWidget(m_whatsNew, 0, Qt::AlignTop);
  column->addLayout(header);

  // The quick actions, each drawn by its command's icon and named by its
  // command's name (New Design by the design's page it makes and the page's
  // own name; mitcad#5860, mitcad#5913, StartResources.hpp); only the dim
  // line is the page's.
  auto* actionRow = new QHBoxLayout;
  actionRow->setSpacing(12);
  const auto actionTile = [this, actionRow](const QString& line, const QString& id) {
    const QString title = startActionName(id, m_host.commandLook);
    auto* tile = new StartTile(StartTile::Kind::Action, startActionIcon(id, m_host.commandLook), title);
    tile->setObjectName(QStringLiteral("startPageAction_") + id);
    tile->setLine(line);
    tile->setKey(m_host.shortcutText ? m_host.shortcutText(id) : QString());
    connect(tile, &QAbstractButton::clicked, this,
            [this, title, id] { choose(plain(title), [this, id] { m_host.trigger(id); }); });
    actionRow->addWidget(tile, 1);
    return tile;
  };
  m_newDesign = actionTile(QString(), QStringLiteral("file.new_design"));
  actionTile(tr("Browse your files"), QStringLiteral("file.open"));
  actionTile(tr("A project and its designs"), QStringLiteral("file.open_project"));
  actionTile(tr("STEP, IGES, DXF and more"), QStringLiteral("file.import"));
  column->addLayout(actionRow);

  // The designs' browser (mitcad#1301), or the tutorials (mitcad#2346,
  // showTutorials), and Resources side by side.
  auto* middle = new QHBoxLayout;
  middle->setSpacing(16);
  m_middle = middle;
  auto* recentPanel = new StartPanel;
  recentPanel->setObjectName(QStringLiteral("startPageRecent"));
  m_designsPanel = recentPanel;
  auto* recentColumn = new QVBoxLayout(recentPanel);
  recentColumn->setContentsMargins(18, 14, 18, 16);
  recentColumn->setSpacing(12);
  // One search over every project and the recent list, and the views.
  auto* recentHeader = new QHBoxLayout;
  recentHeader->setSpacing(6);
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("startPageSearch"));
  m_search->setPlaceholderText(tr("Search designs, projects and folders"));
  m_search->setAccessibleName(tr("Search designs, projects and folders"));
  m_search->setToolTip(tr("Finds the designs, projects and cloud folders whose name holds the text"));
  m_search->setClearButtonEnabled(true);
  m_search->addAction(themeIcon(QStringLiteral("search")), QLineEdit::LeadingPosition);
  m_search->setMinimumWidth(240);
  connect(m_search, &QLineEdit::textChanged, this, [this] { rebuildList(); });
  m_search->installEventFilter(this); // a press gives it the keyboard (eventFilter)
  recentHeader->addWidget(m_search, 1);
  recentHeader->addSpacing(6);
  // The two views in their own group of exclusive buttons.
  auto* views = new QWidget;
  auto* viewRow = new QHBoxLayout(views);
  viewRow->setContentsMargins(0, 0, 0, 0);
  viewRow->setSpacing(2);
  m_cardsView = iconChoice(QStringLiteral("grid"), tr("Show the designs as cards"), QStringLiteral("startPageCards"));
  m_listView = iconChoice(QStringLiteral("parts-list"), tr("Show the designs as a compact list"),
                          QStringLiteral("startPageList"));
  (m_compact ? m_listView : m_cardsView)->setChecked(true);
  connect(m_cardsView, &QToolButton::clicked, this, [this] { setCompact(false); });
  connect(m_listView, &QToolButton::clicked, this, [this] { setCompact(true); });
  viewRow->addWidget(m_cardsView);
  viewRow->addWidget(m_listView);
  recentHeader->addWidget(views);
  recentColumn->addLayout(recentHeader);

  auto* browser = new QHBoxLayout;
  browser->setSpacing(18);
  // Left: Recent, Pinned, the projects, Add project.
  auto* rows = new QWidget;
  rows->setObjectName(QStringLiteral("startPageRows"));
  rows->setFixedWidth(kRowsWidth);
  auto* rowColumn = new QVBoxLayout(rows);
  rowColumn->setContentsMargins(0, 0, 0, 0);
  rowColumn->setSpacing(2);
  auto* recentRow = new StartNavRow(QStringLiteral("version-history"), tr("Recent"));
  recentRow->setObjectName(QStringLiteral("startPageRecentRow"));
  recentRow->setToolTip(tr("Every recent design"));
  recentRow->setCheckable(true);
  m_recentRow = recentRow;
  auto* pinnedRow = new StartNavRow(QStringLiteral("star"), tr("Pinned"));
  pinnedRow->setObjectName(QStringLiteral("startPagePinnedRow"));
  pinnedRow->setToolTip(tr("Only the designs pinned with their star"));
  pinnedRow->setCheckable(true);
  m_pinnedRow = pinnedRow;
  connect(m_recentRow, &QAbstractButton::clicked, this, [this] { selectRow(start::Row()); });
  connect(m_pinnedRow, &QAbstractButton::clicked, this, [this] {
    start::Row row;
    row.kind = start::Row::Kind::Pinned;
    selectRow(row);
  });
  rowColumn->addWidget(m_recentRow);
  rowColumn->addWidget(m_pinnedRow);
  rowColumn->addSpacing(12);
  rowColumn->addStretch(1);
  browser->addWidget(rows, 0);

  // Right: a title, or a project's breadcrumb and folders; the cards.
  m_right = new QWidget;
  m_right->setObjectName(QStringLiteral("startPageDesigns"));
  auto* rightColumn = new QVBoxLayout(m_right);
  rightColumn->setContentsMargins(0, 0, 0, 0);
  rightColumn->setSpacing(10);
  // The project groups after Pinned (mitcad#2336), each with its add row;
  // their notice, add card and cloud project view in the right column.
  buildGroups(rowColumn, rightColumn);
  m_title = heading(tr("Recent designs"), 1.3, QStringLiteral("startPageRecentTitle"));
  rightColumn->addWidget(m_title);
  // A project's breadcrumb, and at its right end the Tree / Cards toggle
  // (mitcad#2093) in its own group of exclusive buttons, with their names
  // where the row has the room (mitcad#7844, fitPlaceRow).
  m_placeRow = new PlaceRow([this] { fitPlaceRow(); });
  m_placeRow->setObjectName(QStringLiteral("startPagePlaceRow"));
  auto* placeRow = new QHBoxLayout(m_placeRow);
  placeRow->setContentsMargins(0, 0, 0, 0);
  placeRow->setSpacing(kPlaceGap);
  m_crumbs = new QWidget;
  m_crumbs->setObjectName(QStringLiteral("startPageCrumbs"));
  m_crumbLayout = new QHBoxLayout(m_crumbs);
  m_crumbLayout->setContentsMargins(0, 0, 0, 0);
  m_crumbLayout->setSpacing(2);
  placeRow->addWidget(m_crumbs, 1);
  auto* placeViews = new QWidget;
  auto* placeViewRow = new QHBoxLayout(placeViews);
  placeViewRow->setContentsMargins(0, 0, 0, 0);
  placeViewRow->setSpacing(kPlaceChoiceGap);
  m_treeView = placeChoice(tr("Tree"), QStringLiteral("folder-tree"), tr("Show the project's folders as a tree"),
                           QStringLiteral("startPageTreeView"));
  m_folderView = placeChoice(tr("Cards"), QStringLiteral("folder-cards"), tr("Show the project one folder at a time"),
                             QStringLiteral("startPageFolderView"));
  (m_view == start::View::Tree ? m_treeView : m_folderView)->setChecked(true);
  connect(m_treeView, &QToolButton::clicked, this, [this] { setView(start::View::Tree); });
  connect(m_folderView, &QToolButton::clicked, this, [this] { setView(start::View::Cards); });
  placeViewRow->addWidget(m_treeView);
  placeViewRow->addWidget(m_folderView);
  // New Folder before the view choices (mitcad#5961): in the folder shown,
  // which in Tree is the folder selected. Not one of the exclusive choices.
  m_placeNewFolder = new QToolButton;
  m_placeNewFolder->setObjectName(QStringLiteral("startPageNewFolder"));
  m_placeNewFolder->setIcon(themeIcon(QStringLiteral("folder")));
  m_placeNewFolder->setIconSize(uiIconSize(18, 18));
  m_placeNewFolder->setToolTip(tr("A new folder in this folder"));
  m_placeNewFolder->setAccessibleName(tr("New Folder"));
  m_placeNewFolder->setAutoRaise(true);
  m_placeNewFolder->setFocusPolicy(Qt::StrongFocus);
  m_placeNewFolder->hide();
  connect(m_placeNewFolder, &QToolButton::clicked, this, [this] {
    if (m_row.kind != start::Row::Kind::Project || !newFolderOffered(m_row.root)) {
      return;
    }
    const QString root = m_row.root;
    const QString folder = m_row.folder;
    choose(QStringLiteral("new folder in %1").arg(logname::file(placeKey(m_keys.value(root), folder))),
           [this, root, folder] { newProjectFolder(root, folder); });
  });
  placeRow->addWidget(m_placeNewFolder, 0, Qt::AlignVCenter);
  placeRow->addWidget(placeViews, 0, Qt::AlignVCenter);
  rightColumn->addWidget(m_placeRow);
  // A cloud project's management card under its breadcrumb (mitcad#2363):
  // its tags, its publication and Publish….
  StartProjectCard::Host cardHost;
  cardHost.spaces = [this]() -> CloudSpaces* { return m_host.spaces ? m_host.spaces() : nullptr; };
  cardHost.community = [this]() -> CloudCommunity* { return m_host.community ? m_host.community() : nullptr; };
  cardHost.service = [this] { return m_host.cloudService ? m_host.cloudService() : QString(); };
  cardHost.openUrl = [this](const QString& url) {
    if (m_host.openUrl) {
      m_host.openUrl(url);
    }
  };
  cardHost.placesChanged = [this] { logPlaces(); };
  cardHost.designsChanged = [this] { showDesignTags(); };
  // Publish…'s Suggest with AI (mitcad#2609).
  cardHost.aiReady = m_host.aiReady;
  cardHost.aiCheck = m_host.aiCheck;
  cardHost.aiSuggest = m_host.aiSuggest;
  cardHost.aiDone = m_host.aiDone;
  m_projectCard = new StartProjectCard(std::move(cardHost));
  rightColumn->addWidget(m_projectCard);
  // Below it the tree (Tree only) beside the folder buttons (Cards only)
  // and the cards.
  auto* tree = new StartTree;
  m_tree = tree;
  m_tree->setObjectName(QStringLiteral("startPageTree"));
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setHeaderHidden(true);
  m_tree->setColumnCount(1);
  m_tree->setIconSize(uiIconSize(16, 16));
  m_tree->setUniformRowHeights(true);
  m_tree->setSelectionMode(QAbstractItemView::SingleSelection);
  m_tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tree->setFocusPolicy(Qt::StrongFocus);
  m_tree->setAccessibleName(tr("Project folders"));
  // On the panel's surface, as the cards beside it: no frame or page of
  // its own.
  m_tree->setFrameShape(QFrame::NoFrame);
  m_tree->setAutoFillBackground(false);
  m_tree->viewport()->setAutoFillBackground(false);
  m_tree->setMinimumWidth(kTreeMinWidth);
  m_tree->setMaximumWidth(kTreeMaxWidth);
  m_tree->setMinimumHeight(kTreeHeight);
  m_tree->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
  // Choosing a folder is walking to it with the breadcrumb.
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* item) {
    if (m_treeBuilding || item == nullptr || m_row.kind != start::Row::Kind::Project) {
      return;
    }
    const QString folder = item->data(0, kTreeFolderRole).toString();
    if (folder == m_row.folder) {
      return;
    }
    start::Row row = m_row;
    row.folder = folder;
    selectRow(row);
  });
  // A folder folded or unfolded (a click on its arrow, Left or Right).
  connect(m_tree, &QTreeWidget::itemExpanded, this, [this](QTreeWidgetItem* item) {
    if (!m_treeBuilding) {
      qInfo().noquote() << QStringLiteral("Start page tree unfolded: %1")
                               .arg(logname::file(item->data(0, kTreeKeyRole).toString()));
    }
    logPlaces();
  });
  connect(m_tree, &QTreeWidget::itemCollapsed, this, [this](QTreeWidgetItem* item) {
    if (!m_treeBuilding) {
      qInfo().noquote() << QStringLiteral("Start page tree folded: %1")
                               .arg(logname::file(item->data(0, kTreeKeyRole).toString()));
    }
    logPlaces();
  });
  connect(m_tree->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
  // Enter on a folder goes into it: unfolded, the keyboard on its first
  // card (where Enter opens the design).
  tree->keys = [this](QKeyEvent* event) {
    if (event->key() != Qt::Key_Return && event->key() != Qt::Key_Enter) {
      return false;
    }
    if (QTreeWidgetItem* item = m_tree->currentItem(); item != nullptr && item->childCount() > 0) {
      item->setExpanded(true);
    }
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      auto* card = static_cast<RecentCard*>(widget.data());
      if (card != nullptr && card->isVisible()) {
        // The focus scrolls the list to the card (revealInList); the page
        // moves only where the window is lower than the page.
        card->setFocus(Qt::TabFocusReason);
        m_scroll->ensureWidgetVisible(card);
        qInfo().noquote() << QStringLiteral("Start page keyboard: card %1").arg(logname::file(card->design().key));
        break;
      }
    }
    return true;
  };
  // A folder row's or the project's top row's New Folder… (mitcad#5961).
  m_tree->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_tree, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) {
    QTreeWidgetItem* item = m_tree->itemAt(at);
    if (item == nullptr || m_row.kind != start::Row::Kind::Project) {
      return;
    }
    showFolderMenu(m_row.root, item->data(0, kTreeFolderRole).toString(), m_tree->viewport()->mapToGlobal(at));
  });
  m_tree->viewport()->installEventFilter(this); // a press gives it the keyboard (eventFilter)
  // The tree and the designs beside it in a splitter: the tree's width is
  // dragged at its edge and kept for the next start.
  auto* placeSplit = new QSplitter(Qt::Horizontal);
  placeSplit->setObjectName(QStringLiteral("startPagePlaceSplit"));
  placeSplit->setChildrenCollapsible(false);
  placeSplit->setHandleWidth(14);
  placeSplit->addWidget(m_tree);
  m_placeSplit = placeSplit;
  m_listSide = new QWidget;
  m_listSide->setObjectName(QStringLiteral("startPageListSide"));
  auto* listColumn = new QVBoxLayout(m_listSide);
  listColumn->setContentsMargins(0, 0, 0, 0);
  listColumn->setSpacing(10);
  // In a scroll area of its own (mitcad#6967).
  m_listScroll = new ListScroll(m_listSide);
  placeSplit->addWidget(m_listScroll);
  placeSplit->setStretchFactor(0, 0);
  placeSplit->setStretchFactor(1, 1);
  const int treeWidth =
      std::clamp(QSettings().value(kTreeWidthKey, kTreeWidth).toInt(), kTreeMinWidth, kTreeMaxWidth);
  placeSplit->setSizes({treeWidth, 1000});
  connect(placeSplit, &QSplitter::splitterMoved, this, [this, placeSplit] {
    const int width = placeSplit->sizes().value(0);
    if (width > 0) {
      QSettings().setValue(kTreeWidthKey, width);
    }
    logPlaces();
  });
  // The splitter itself in the column, not inside a layout of its own: a
  // hidden widget takes no room, whereas an empty nested layout keeps its
  // share of the stretch and pushed the add card, the Community view and a
  // cloud project's view down (mitcad#2344).
  rightColumn->addWidget(placeSplit, 1);
  // The search's projects and folders above its designs (mitcad#2336).
  listColumn->addWidget(m_found);
  m_folders = new QWidget;
  m_folders->setObjectName(QStringLiteral("startPageFolders"));
  m_folderGrid = new QGridLayout(m_folders);
  m_folderGrid->setContentsMargins(0, 0, 0, 0);
  m_folderGrid->setHorizontalSpacing(8);
  m_folderGrid->setVerticalSpacing(6);
  listColumn->addWidget(m_folders);
  m_cards = new QWidget;
  m_cards->setObjectName(QStringLiteral("startPageCardsArea"));
  m_cardGrid = new QGridLayout(m_cards);
  m_cardGrid->setContentsMargins(0, 0, 0, 0);
  m_cardGrid->setHorizontalSpacing(12);
  m_cardGrid->setVerticalSpacing(10);
  listColumn->addWidget(m_cards);
  m_empty = new QLabel;
  m_empty->setObjectName(QStringLiteral("startPageEmpty"));
  m_empty->setWordWrap(true);
  m_empty->setAlignment(Qt::AlignCenter);
  m_empty->setMinimumHeight(80);
  setRoleStyleSheet(m_empty, ColorRole::TextSecondary);
  listColumn->addWidget(m_empty);
  listColumn->addStretch(1);
  m_listScroll->installEventFilter(this);
  m_listScroll->viewport()->installEventFilter(this); // its width sets the grids' columns
  // The splitter shows only while the tree or the designs do: empty, it
  // would take the column's height from the add card, the Community view
  // and a cloud project's view (eventFilter).
  m_tree->installEventFilter(this);
  // The Community row and its view (mitcad#2335), after the groups.
  buildCommunity(rowColumn, rightColumn);
  // A group's add card and a cloud project that is not on this computer
  // (mitcad#2336), in the cards' place.
  rightColumn->addWidget(m_addCard, 1);
  rightColumn->addWidget(m_cloudOnly, 1);
  browser->addWidget(m_right, 1);
  // The browser takes the panel's height: the panel reaches the footer.
  recentColumn->addLayout(browser, 1);
  m_placeRow->hide();
  m_tree->hide();
  m_folders->hide();
  m_dropArea = new StartDropArea;
  m_dropArea->setObjectName(QStringLiteral("startPageDrop"));
  recentColumn->addWidget(m_dropArea);
  middle->addWidget(recentPanel, 3);

  auto* resources = new StartPanel;
  resources->setObjectName(QStringLiteral("startPageResources"));
  resources->setMinimumWidth(260);
  resources->setMaximumWidth(360);
  auto* resourceColumn = new QVBoxLayout(resources);
  resourceColumn->setContentsMargins(14, 14, 14, 14);
  resourceColumn->setSpacing(2);
  auto* resourceTitle = heading(tr("Resources"), 1.3, QStringLiteral("startPageResourcesTitle"));
  resourceTitle->setContentsMargins(4, 0, 0, 6);
  resourceColumn->addWidget(resourceTitle);
  // Each row is a command of the window with its own name and icon, as the
  // menus and the command search show it (mitcad#5576, StartResources.hpp);
  // the tutorials to start, shown in the centre, only where the window has
  // them (mitcad#2346).
  for (const StartResource& resource : startResources(m_host.commandLook, bool(m_host.tutorials))) {
    auto* tile = new StartTile(StartTile::Kind::Resource, resource.icon, resource.name);
    tile->setObjectName(QStringLiteral("startPageResource_") + resource.id);
    tile->setLine(resource.line);
    connect(tile, &QAbstractButton::clicked, this, [this, title = resource.name, id = resource.id] {
      choose(plain(title), [this, id] { m_host.trigger(id); });
    });
    resourceColumn->addWidget(tile);
    m_resourceTiles << tile;
  }
  resourceColumn->addStretch(1);
  m_resources = resources;
  // The right column: Resources and, where the window has a cloud, the
  // MitCad Cloud card under it (mitcad#2322), both at the top.
  auto* side = new QVBoxLayout;
  side->setContentsMargins(0, 0, 0, 0);
  side->setSpacing(kSideGap);
  side->addWidget(resources);
  if (m_host.cloudService) {
    buildCloudCard(side);
  }
  side->addStretch(1);
  middle->addLayout(side, 1);
  // The page's height, or the content's, changed: the right column fitted
  // to it (fitSide, eventFilter).
  m_scroll->viewport()->installEventFilter(this);
  m_scroll->widget()->installEventFilter(this);
  // The browser's panel fills the page's height down to the footer, and more
  // designs than fit scroll in it (ListScroll); the page scrolls only in a
  // window lower than its least height.
  column->addLayout(middle, 1);
  m_column->addWidget(m_scroll, 1);

  // No footer (owner 23.11.2026): the Start page is shown at every launch,
  // Preferences is the window's own, and reports go through Send Feedback
  // and the MitCad Cloud card.

  hide();
  viewer->installEventFilter(this);
  // Below the rows that float over the view (the Floating title row), as
  // they come and go.
  connect(viewer, &OcctViewer::overlayInsetsChanged, this, [this] {
    if (!isHidden()) {
      place();
    }
  });
  connect(m_scroll->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
  connect(m_scroll->horizontalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
  // Whether the page scrolls up and down, as it changes (mitcad#5502).
  connect(m_scroll->verticalScrollBar(), &QScrollBar::rangeChanged, this, [this] { logScroll(); });
  // The designs' list in its own area likewise (mitcad#6967).
  connect(m_listScroll->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { logPlaces(); });
  connect(m_listScroll->verticalScrollBar(), &QScrollBar::rangeChanged, this, [this] { logScroll(); });
  new PlaceWatcher(this, [this] { logPlaces(); });
  // Each control logged too: the page's own layout moves them without the
  // page moving (the list grows or shrinks, the scroll bar comes or goes),
  // and a click goes where they are now.
  for (QAbstractButton* button : findChildren<QAbstractButton*>()) {
    new PlaceWatcher(button, [this] { logPlaces(); });
  }
  for (QWidget* control : {static_cast<QWidget*>(m_search), m_dropArea, static_cast<QWidget*>(m_tree)}) {
    new PlaceWatcher(control, [this] { logPlaces(); });
  }
}

StartPage::~StartPage() {
  if (m_dragCursor) {
    QApplication::restoreOverrideCursor();
  }
}

void StartPage::showPage() {
  // Each show logs the page's lists again.
  m_loggedList.clear();
  m_loggedPlaces.clear();
  m_loggedProjects.clear();
  m_loggedPlace.clear();
  m_loggedSearch.clear();
  m_loggedCards.clear();
  m_loggedView.clear();
  m_loggedTree.clear();
  m_loggedCloud.clear();
  m_loggedCommunity.clear();
  m_loggedFound.clear();
  m_loggedScroll.clear();
  m_loggedListScroll.clear();
  m_loggedNotice.clear();
  m_groups->forgetLogged();
  // The git projects synced in the background once read (mitcad#2348).
  m_readForShow = true;
  refresh();
  place();
  show();
  raise();
  fillCloud();
  // The cloud card's activity at each show and every few minutes while the
  // page shows (mitcad#2347); nothing while off or without an account.
  if (m_activity != nullptr) {
    m_activity->forgetLogged();
    m_activity->pageShown();
  }
  fillCommunity();
  // The cloud groups' listings once per show (mitcad#2336); nothing while
  // MitCad Cloud is off or without an account.
  watchSpaces();
  if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr) {
    cloud->load();
  }
  m_groups->rebuild();
  // The view's own controls (the home button, the cube's arrows, the
  // version) raise themselves when the view changes: the page goes back
  // above them at once (eventFilter).
  for (QWidget* overlay : m_viewer->findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
    if (overlay != this) {
      overlay->installEventFilter(this);
    }
  }
  // The workspace tabs (shown with the window, after a start on the page)
  // and the message band (shown and hidden with its messages) place the
  // page again.
  for (QWidget* bar : {m_host.tabBar ? m_host.tabBar() : nullptr, m_host.bottomBar ? m_host.bottomBar() : nullptr}) {
    if (bar != nullptr && !m_bars.contains(bar)) {
      bar->installEventFilter(this);
      m_bars.append(bar);
    }
  }
  qInfo().noquote() << QStringLiteral("Start page shown");
  logGeometry();
  setFocus(Qt::OtherFocusReason);
  logPlaces();
}

void StartPage::logGeometry() const {
  // Where it is in the window, over which view, at which scale
  // (mitcad#2975): a page that does not show at a fractional display scale
  // is told from one that is not where the view is. At launch the page
  // shows before the window is laid out, over a view still at its first
  // small size; place() logs it again once it follows the view.
  if (const QWidget* top = window()) {
    const QPoint at = mapTo(top, QPoint(0, 0));
    const QPoint viewAt = m_viewer->mapTo(top, QPoint(0, 0));
    qInfo().noquote() << QStringLiteral("Start page geometry: %1,%2 %3x%4 over the view at %5,%6 %7x%8, "
                                        "window %9x%10, scale %11")
                             .arg(at.x())
                             .arg(at.y())
                             .arg(width())
                             .arg(height())
                             .arg(viewAt.x())
                             .arg(viewAt.y())
                             .arg(m_viewer->width())
                             .arg(m_viewer->height())
                             .arg(top->width())
                             .arg(top->height())
                             .arg(devicePixelRatioF());
  }
}

void StartPage::hidePage() {
  if (isHidden()) {
    return;
  }
  hide();
  endCardDrag(QStringLiteral("the page is hidden"));
  setDropActive(false);
  if (m_activity != nullptr) {
    m_activity->pageHidden();
  }
  // An add card left open goes with the page: the column as it was next
  // time (mitcad#2336).
  m_adding = false;
  qInfo().noquote() << QStringLiteral("Start page hidden");
}

void StartPage::refresh() {
  const QString units = m_host.defaultUnits ? m_host.defaultUnits() : QStringLiteral("mm");
  static_cast<StartTile*>(m_newDesign)->setLine(tr("Default units: %1").arg(units));
  qInfo().noquote() << QStringLiteral("Start page new design units: %1").arg(units);
  m_designs = recent::load();
  rebuildList();
  // The projects again (a design saved, a project added or synced).
  loadProjects();
}

void StartPage::place() {
  // Below the rows over the view's top, or right below the workspace tabs
  // where they float over it (the Floating title row): the Start tab's
  // empty row of groups under them takes no room.
  int top = m_viewer->overlayInsets().top();
  if (QWidget* bar = m_host.tabBar ? m_host.tabBar() : nullptr;
      bar != nullptr && bar->isVisible() && bar->window() == m_viewer->window()) {
    const int bottom = bar->mapTo(bar->window(), QPoint(0, bar->height())).y() -
                       m_viewer->mapTo(m_viewer->window(), QPoint(0, 0)).y();
    top = std::clamp(bottom, 0, top);
  }
  // Above the band that floats over the view's bottom (the Floating
  // layout's message band, in full or as its stub), while it shows; it may
  // be a window of its own (native glass): compared on the screen.
  int below = 0;
  if (QWidget* band = m_host.bottomBar ? m_host.bottomBar() : nullptr; band != nullptr && band->isVisible()) {
    const int bandTop = m_viewer->mapFromGlobal(band->mapToGlobal(QPoint(0, 0))).y();
    if (bandTop > 0 && bandTop < m_viewer->height()) {
      below = m_viewer->height() - bandTop;
    }
  }
  if (m_host.bottomInset) {
    below = std::max(below, m_host.bottomInset());
  }
  // The rounded backdrop between them (mitcad#1439), the content inside it.
  if (top != m_backdropTop || below != m_backdropBelow) {
    m_backdropTop = top;
    m_backdropBelow = below;
    update();
  }
  const QMargins margins = start::backdropMargins(kBackdropInset, top, below, kBackdropGap) +
                           QMargins(kBackdropPadding, kBackdropPadding, kBackdropPadding, kBackdropPadding);
  if (m_column->contentsMargins() != margins) {
    m_column->setContentsMargins(margins);
    qDebug().noquote() << QStringLiteral("Start page margins: top %1, bottom %2").arg(margins.top()).arg(margins.bottom());
  }
  if (geometry() != m_viewer->rect()) {
    setGeometry(m_viewer->rect());
    if (!isHidden()) {
      logGeometry();
    }
  }
}

void StartPage::placeSoon() {
  if (m_placeQueued) {
    return;
  }
  m_placeQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_placeQueued = false;
    if (!isHidden()) {
      place();
    }
  });
}

bool StartPage::listHeld() const {
  const auto down = [](const QPair<QPointer<QAbstractButton>, QString>& button) {
    return HeldRows::down(button.first.data());
  };
  return std::any_of(m_cardWidgets.cbegin(), m_cardWidgets.cend(),
                     [](const QPointer<QWidget>& widget) {
                       const auto* card = static_cast<const RecentCard*>(widget.data());
                       return card != nullptr && card->held();
                     }) ||
         std::any_of(m_folderButtons.cbegin(), m_folderButtons.cend(), down) ||
         std::any_of(m_crumbButtons.cbegin(), m_crumbButtons.cend(), down) ||
         std::any_of(m_foundButtons.cbegin(), m_foundButtons.cend(), down);
}

void StartPage::rebuildList() {
  if (m_cardDrag.dragging()) {
    // The folders stay under the pointer (mitcad#7379): made again with the
    // drag's end (start::CardDrag).
    if (!m_held.due()) {
      qInfo().noquote() << QStringLiteral("Start page kept as it was while a design was dragged");
    }
    m_held.putOff(true);
    return;
  }
  markRows();
  // Not between a press in the list and its release: the click would be
  // lost (mitcad#7274).
  if (m_held.putOff(listHeld())) {
    return;
  }
  if (showAdding()) {
    return;
  }
  if (showCommunity()) {
    return;
  }
  if (showCloudProject()) {
    return;
  }
  const QString search = m_search->text().trimmed();
  const QStringList pinned = recent::pinnedPaths();
  showFound(search);
  if (!search.isEmpty()) {
    // One search over every project and the recent list, and the projects
    // and cloud folders by name (mitcad#2336, from what was fetched).
    m_title->setText(tr("Search results"));
    m_title->show();
    rebuildPlace(nullptr, {});
    const QVector<start::Card> found = start::searchCards(m_projects, m_keys, m_designs, search, pinned);
    m_empty->setText(m_foundButtons.isEmpty() ? tr("No designs match.") : tr("No designs match; the projects and folders above do."));
    showCards(found);
    const QString line = start::searchLine(found);
    if (line != m_loggedSearch) {
      m_loggedSearch = line;
      qInfo().noquote() << line;
      for (const start::Card& card : found) {
        qInfo().noquote() << QStringLiteral("Start page search result: %1 (%2)")
                                 .arg(logname::file(card.key), logname::file(card.location));
      }
    }
    // The row's list is logged again when the search ends.
    m_loggedList.clear();
    m_loggedPlace.clear();
    findPreviews();
    return;
  }
  m_loggedSearch.clear();
  if (m_row.kind == start::Row::Kind::Project) {
    const ProjectRow* project = findProject(m_projects, m_row.root);
    m_loggedList.clear();
    if (project == nullptr) {
      // Not read yet (projectsRead shows it, or the recent designs when it
      // is gone).
      m_title->setText(tr("Projects"));
      m_title->show();
      rebuildPlace(nullptr, {});
      m_empty->setText(tr("Reading the projects…"));
      showCards({});
      return;
    }
    m_title->hide();
    const QString key = m_keys.value(project->root);
    const QVector<BrowserEntry> entries = folderContents(*project, key, m_row.folder);
    rebuildPlace(project, start::placeFolders(entries));
    // Tree shows the folder's other files too, after its designs
    // (mitcad#7844); Cards the designs alone, as before.
    const bool withFiles = m_view == start::View::Tree;
    m_empty->setText(withFiles ? tr("No designs or other files in this folder.") : tr("No designs in this folder."));
    showCards(start::placeCards(entries, pinned, withFiles));
    const QString line = start::placeLine(placeKey(key, m_row.folder), entries);
    const QString view = QStringLiteral("Start page browse view: %1").arg(start::viewWord(m_view));
    if (view != m_loggedView) {
      m_loggedView = view;
      qInfo().noquote() << view;
    }
    if (line != m_loggedPlace) {
      m_loggedPlace = line;
      qInfo().noquote() << line;
    }
    if (m_view == start::View::Tree) {
      const QString tree = start::treeLine(*project, key, m_row.folder);
      if (tree != m_loggedTree) {
        m_loggedTree = tree;
        qInfo().noquote() << tree;
      }
    }
    findPreviews();
    return;
  }
  m_loggedPlace.clear();
  m_loggedCards.clear();
  const bool pinnedOnly = m_row.kind == start::Row::Kind::Pinned;
  m_title->setText(pinnedOnly ? tr("Pinned designs") : tr("Recent designs"));
  m_title->show();
  rebuildPlace(nullptr, {});
  const QList<RecentDesign> shown = recent::filter(m_designs, pinnedOnly, QString());
  QVector<start::Card> cards;
  QStringList names;
  for (const RecentDesign& design : shown) {
    cards << start::recentCard(design);
    names << QStringLiteral("%1 (%2)").arg(design.name, design.missing           ? QStringLiteral("missing")
                                                        : design.preview.isEmpty() ? QStringLiteral("no preview")
                                                                                   : QStringLiteral("preview"));
  }
  if (m_designs.isEmpty()) {
    m_empty->setText(tr("No recent designs yet. A design you open or save shows here."));
  } else {
    m_empty->setText(tr("No pinned designs. The star on a design pins it."));
  }
  showCards(cards);
  const QString line = QStringLiteral("Start page recent designs (%1): %2")
                           .arg(pinnedOnly ? QStringLiteral("pinned") : QStringLiteral("all"),
                                names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(" | ")));
  if (line != m_loggedList) {
    m_loggedList = line;
    qInfo().noquote() << line;
  }
}

void StartPage::showCards(const QVector<start::Card>& cards) {
  keepListPlace();
  // The keyboard's card goes: the focus passes on over the cards that go
  // after it, which is no reason to scroll to them.
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (widget) {
      widget->removeEventFilter(this);
    }
  }
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    if (widget) {
      widget->hide();
      m_cardGrid->removeWidget(widget);
      widget->deleteLater();
    }
  }
  m_cardWidgets.clear();
  for (const start::Card& design : cards) {
    auto* card = new RecentCard(
        design, m_compact, [this, design] { togglePin(design); },
        [this, design](const QPoint& global) {
          if (design.kind == start::Card::Kind::File) {
            showFileMenu(design, global);
          } else {
            showCardMenu(design, global);
          }
        },
        [this, design] { removeDesign(design); });
    card->setObjectName(QStringLiteral("startPageCard"));
    connect(card, &QAbstractButton::clicked, this, [this, design] {
      if (design.kind == start::Card::Kind::File) {
        openOtherFile(design);
        return;
      }
      if (design.missing) {
        qInfo().noquote() << QStringLiteral("Start page card missing: %1").arg(logname::design(design.name));
        return;
      }
      // As a recent card: the design opens and joins the recent list.
      choose(QStringLiteral("open %1").arg(design.name), [this, path = design.path] { m_host.open(path); });
    });
    m_held.watch(card);
    if (QAbstractButton* remove = card->removeButton()) {
      m_held.watch(remove);
    }
    m_cardWidgets.append(card);
    card->installEventFilter(this); // the keyboard on it scrolls the list to it (eventFilter)
    new PlaceWatcher(card, [this] { logPlaces(); });
  }
  m_cards->setVisible(!cards.isEmpty());
  m_empty->setVisible(cards.isEmpty());
  m_cardColumns = 0; // placed again
  layoutGrids();
  if (m_cards->isVisible()) {
    // In their places now, not with the event loop's next turn: a click kept
    // back while a command ran can come before it (mitcad#8188).
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      widget->show();
    }
    m_cardGrid->activate();
  }
  showDesignTags();
  logPlaces();
}

void StartPage::keepListPlace() {
  const QString search = m_search->text().trimmed();
  const QString place = QStringList{QString::number(static_cast<int>(m_row.kind)), m_row.root, m_row.folder, search,
                                    m_compact ? QStringLiteral("list") : QStringLiteral("cards")}
                            .join(QLatin1Char('\n'));
  if (place != m_listPlace) {
    m_listPlace = place;
    m_listKeep = 0;
  } else if (!m_listKeepQueued) {
    m_listKeep = m_listScroll->verticalScrollBar()->value();
  }
  if (m_listKeepQueued) {
    return;
  }
  m_listKeepQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_listKeepQueued = false;
    // The new cards laid out and the list's scroll range set for them. A
    // layout shows a widget added to it by a call of its own from the event
    // loop, which on Windows comes after this one (a zero timer waits there
    // in the same queue): with the cards still hidden the list had no range
    // and went to its top. Shown here, the order does not matter.
    // Those hidden on purpose (the cards before, about to go) stay so.
    for (const QWidget* part : {m_found, m_folders, m_cards}) {
      for (QWidget* widget : part->findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
        if (widget->isHidden() && !widget->testAttribute(Qt::WA_WState_ExplicitShowHide)) {
          widget->show();
        }
      }
    }
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    m_listScroll->verticalScrollBar()->setValue(m_listKeep);
  });
}

void StartPage::revealInList(QWidget* widget) {
  QScrollBar* bar = m_listScroll->verticalScrollBar();
  const int before = bar->value();
  m_listScroll->ensureWidgetVisible(widget, 0, kListRevealMargin);
  m_listKeep = bar->value(); // a place still to be kept (keepListPlace) is this one now
  if (bar->value() == before) {
    return;
  }
  for (const QPointer<QWidget>& each : std::as_const(m_cardWidgets)) {
    if (each == widget) {
      qInfo().noquote() << QStringLiteral("Start page list scrolled to card %1: %2 of %3 px")
                               .arg(logname::file(static_cast<RecentCard*>(widget)->design().key))
                               .arg(bar->value())
                               .arg(bar->maximum());
    }
  }
}

void StartPage::showDesignTags() {
  for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
    auto* card = static_cast<RecentCard*>(widget.data());
    if (card == nullptr) {
      continue;
    }
    const spaces::Design* design = m_projectCard != nullptr && m_projectCard->isVisible()
                                       ? m_projectCard->design(card->design().path)
                                       : nullptr;
    const QStringList tags = design != nullptr ? design->tags : QStringList();
    if (tags == card->tags()) {
      continue;
    }
    card->setTags(tags);
    qInfo().noquote() << QStringLiteral("Start page card tags %1: %2")
                             .arg(logname::file(card->design().key),
                                  tags.isEmpty() ? QStringLiteral("none") : tags.join(QStringLiteral(" | ")));
  }
}

void StartPage::editDesignTags(const start::Card& card) {
  const auto widgetOf = [this](const QString& path) -> RecentCard* {
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      auto* found = static_cast<RecentCard*>(widget.data());
      if (found != nullptr && found->design().path == path) {
        return found;
      }
    }
    return nullptr;
  };
  RecentCard* widget = widgetOf(card.path);
  const spaces::Design* design = m_projectCard != nullptr ? m_projectCard->design(card.path) : nullptr;
  if (widget == nullptr || design == nullptr) {
    return;
  }
  const QString fileId = design->fileId;
  qInfo().noquote() << QStringLiteral("Start page card tags field: %1").arg(logname::design(card.name));
  widget->editTags(
      [this, widgetOf, fileId, name = card.name, path = card.path](const QString& text) {
        CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
        if (cloud == nullptr) {
          return;
        }
        const QStringList tags = spaces::tagsFromText(text);
        cloud->setTags(
            fileId, tags,
            [this, widgetOf, fileId, name, path, tags](const QString& error, bool) {
              RecentCard* shown = widgetOf(path);
              if (!error.isEmpty()) {
                if (shown != nullptr) {
                  shown->tagsRefused(error);
                }
                qInfo().noquote() << QStringLiteral("Start page card tags refused: %1").arg(logname::text(error));
                return;
              }
              if (m_projectCard != nullptr) {
                m_projectCard->setDesignTags(fileId, tags);
              }
              if (shown != nullptr) {
                shown->closeTags();
                shown->setTags(tags);
              }
              qInfo().noquote() << QStringLiteral("Start page card tags: %1: %2")
                                       .arg(logname::design(name), tags.isEmpty() ? QStringLiteral("none")
                                                                 : tags.join(QStringLiteral(" | ")));
              logPlaces();
            },
            name);
      },
      [this, name = card.name] {
        qInfo().noquote() << QStringLiteral("Start page card tags field closed: %1").arg(logname::design(name));
        logPlaces();
      });
  logPlaces();
}

void StartPage::rebuildPlace(const ProjectRow* project, const QVector<BrowserEntry>& folders) {
  clearLayout(m_crumbLayout);
  m_crumbButtons.clear();
  for (const auto& folder : std::as_const(m_folderButtons)) {
    if (folder.first) {
      folder.first->removeEventFilter(this);
      folder.first->hide();
      m_folderGrid->removeWidget(folder.first);
      folder.first->deleteLater();
    }
  }
  m_folderButtons.clear();
  const bool tree = project != nullptr && m_view == start::View::Tree;
  m_placeRow->setVisible(project != nullptr);
  // New Folder only where the Projects panel offers it (mitcad#5961).
  m_placeNewFolder->setVisible(project != nullptr && newFolderOffered(project->root));
  // A MitCad Cloud working copy's card; none for other projects.
  if (project != nullptr && project->kind == ProjectRow::Kind::MitCadCloud && !project->cloudProjectId.isEmpty()) {
    m_projectCard->showProject(project->cloudProjectId, project->root);
  } else {
    m_projectCard->hide();
  }
  m_tree->setVisible(tree);
  // In Tree the tree has the folders: no buttons of them.
  m_folders->setVisible(project != nullptr && !tree && !folders.isEmpty());
  if (project == nullptr) {
    return;
  }
  if (tree) {
    rebuildTree(*project);
  }
  const QString root = project->root;
  const QString key = m_keys.value(root);
  // A working copy's cloud place first (mitcad#2336): its group and
  // folders, as words ("My public projects › Workshop ›").
  if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
      cloud != nullptr && project->kind == ProjectRow::Kind::MitCadCloud && cloud->item(project->cloudProjectId) != nullptr) {
    QStringList place = cloud->pathText(project->cloudProjectId).split(QStringLiteral(" › "));
    place.removeLast();
    for (const QString& part : std::as_const(place)) {
      auto* label = new QLabel(part);
      label->setObjectName(QStringLiteral("startPageCloudCrumb"));
      label->setFont(scaledFont(label, 1.2, false));
      setRoleStyleSheet(label, ColorRole::TextSecondary);
      m_crumbLayout->addWidget(label);
      auto* separator = new QLabel(QString(QChar(0x203A)));
      separator->setFont(scaledFont(separator, 1.2, false));
      setRoleStyleSheet(separator, ColorRole::TextSecondary);
      m_crumbLayout->addWidget(separator);
    }
  }
  // The breadcrumb: the project, then each folder down to the place; each
  // part goes there.
  const QVector<BrowserPathPart> parts = pathParts(*project, m_row.folder);
  for (int i = 0; i < parts.size(); ++i) {
    if (i > 0) {
      auto* separator = new QLabel(QString(QChar(0x203A)));
      separator->setFont(scaledFont(separator, 1.2, false));
      setRoleStyleSheet(separator, ColorRole::TextSecondary);
      m_crumbLayout->addWidget(separator);
    }
    auto* crumb = new PlaceCrumb;
    crumb->setObjectName(QStringLiteral("startPageCrumb"));
    crumb->setText(parts[i].text);
    crumb->setAutoRaise(true);
    crumb->setCursor(Qt::PointingHandCursor);
    crumb->setFocusPolicy(Qt::StrongFocus);
    crumb->setFont(scaledFont(crumb, 1.2, i == parts.size() - 1));
    crumb->setToolTip(QDir::toNativeSeparators(QDir(root).filePath(parts[i].place.folder)));
    crumb->setProperty(kDropFolderProperty, parts[i].place.folder);
    if (i == 0) {
      // The project's one icon (mitcad#2336).
      crumb->setIcon(themeIcon(spaces::projectIcon(*project, RowMarks())));
      crumb->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    }
    const QString folder = parts[i].place.folder;
    connect(crumb, &QToolButton::clicked, this, [this, root, folder] {
      start::Row row;
      row.kind = start::Row::Kind::Project;
      row.root = root;
      row.folder = folder;
      selectRow(row);
    });
    m_held.watch(crumb);
    m_crumbLayout->addWidget(crumb);
    m_crumbButtons.append(qMakePair(QPointer<QAbstractButton>(crumb), placeKey(key, folder)));
    new PlaceWatcher(crumb, [this] { logPlaces(); });
  }
  m_crumbLayout->addStretch(1);
  // The place's sub-folders: low buttons in rows.
  for (const BrowserEntry& entry : tree ? QVector<BrowserEntry>() : folders) {
    auto* button = new QToolButton;
    button->setObjectName(QStringLiteral("startPageFolder"));
    button->setText(entry.name);
    button->setIcon(themeIcon(QStringLiteral("folder")));
    button->setIconSize(uiIconSize(18, 18));
    button->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    button->setCursor(Qt::PointingHandCursor);
    button->setFocusPolicy(Qt::StrongFocus);
    button->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    button->setMinimumHeight(32);
    button->setToolTip(QDir::toNativeSeparators(QDir(root).filePath(entry.path)));
    button->setProperty(kDropFolderProperty, entry.path);
    const QString folder = entry.path;
    connect(button, &QToolButton::clicked, this, [this, root, folder] {
      start::Row row;
      row.kind = start::Row::Kind::Project;
      row.root = root;
      row.folder = folder;
      selectRow(row);
    });
    m_held.watch(button);
    // Its New Folder… makes the folder inside it (mitcad#5961).
    button->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(button, &QWidget::customContextMenuRequested, this, [this, button, root, folder](const QPoint& at) {
      showFolderMenu(root, folder, button->mapToGlobal(at));
    });
    m_folderButtons.append(qMakePair(QPointer<QAbstractButton>(button), entry.key()));
    button->installEventFilter(this); // as the cards (showCards)
    new PlaceWatcher(button, [this] { logPlaces(); });
  }
  m_folderColumns = 0; // placed again
  layoutGrids();
}

void StartPage::fitPlaceRow() {
  auto* tree = static_cast<PlaceChoice*>(m_treeView);
  auto* cards = static_cast<PlaceChoice*>(m_folderView);
  // By the row's width alone, which is the same with the names and without
  // them: the choice cannot swing between the two.
  int needed = m_crumbLayout->sizeHint().width() + kPlaceGap + tree->namedWidth() + kPlaceChoiceGap + cards->namedWidth();
  if (!m_placeNewFolder->isHidden()) {
    needed += m_placeNewFolder->sizeHint().width() + kPlaceGap;
  }
  const bool named = needed <= m_placeRow->width();
  if (tree->named() == named) {
    return;
  }
  tree->setNamed(named);
  cards->setNamed(named);
  qInfo().noquote() << QStringLiteral("Start page browse choices: %1")
                           .arg(named ? QStringLiteral("names") : QStringLiteral("icons"));
  logPlaces();
}

void StartPage::layoutGrids() {
  // The width the list shows, without its scroll bar: m_listSide itself
  // stays as wide as the columns it has, and would be cut off instead of
  // getting fewer (mitcad#6967).
  const int shown = m_listScroll->viewport()->width();
  const int across = shown > 0 ? shown : 2 * kCardWidth + 12;
  const int cardColumns = m_compact ? 1 : std::clamp((across + 12) / (kCardWidth + 12), 1, 3);
  if (cardColumns != m_cardColumns) {
    m_cardColumns = cardColumns;
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      if (widget) {
        m_cardGrid->removeWidget(widget);
      }
    }
    int index = 0;
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      if (widget) {
        m_cardGrid->addWidget(widget, index / cardColumns, index % cardColumns);
        ++index;
      }
    }
    for (int column = 0; column < 3; ++column) {
      m_cardGrid->setColumnStretch(column, column < cardColumns ? 1 : 0);
    }
  }
  const int folderColumns = std::clamp((across + 8) / (kFolderWidth + 8), 1, 8);
  if (folderColumns != m_folderColumns) {
    m_folderColumns = folderColumns;
    for (const auto& folder : std::as_const(m_folderButtons)) {
      if (folder.first) {
        m_folderGrid->removeWidget(folder.first);
      }
    }
    int index = 0;
    for (const auto& folder : std::as_const(m_folderButtons)) {
      if (folder.first) {
        m_folderGrid->addWidget(folder.first, index / folderColumns, index % folderColumns);
        ++index;
      }
    }
    for (int column = 0; column < 8; ++column) {
      m_folderGrid->setColumnStretch(column, column < folderColumns ? 1 : 0);
    }
  }
}

void StartPage::findPreviews() {
  // Once the cards show: a project's are there at once with the type's
  // icon, their previews follow from this computer's previews only.
  if (m_previewsQueued) {
    return;
  }
  m_previewsQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_previewsQueued = false;
    if (m_row.kind != start::Row::Kind::Project && m_search->text().trimmed().isEmpty()) {
      return; // the recent list's cards have theirs (recent::load)
    }
    QStringList words;
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      auto* card = static_cast<RecentCard*>(widget.data());
      if (card == nullptr) {
        continue;
      }
      start::Card found = card->design();
      start::findLocally(&found);
      card->setFound(found);
      words << QStringLiteral("%1 (%2)").arg(logname::file(found.key),
                                             card->otherFile()         ? card->typeIconText()
                                             : found.missing           ? QStringLiteral("missing")
                                             : found.preview.isEmpty() ? QStringLiteral("no preview")
                                                                       : QStringLiteral("preview"));
    }
    const QString line = QStringLiteral("Start page cards: %1")
                             .arg(words.isEmpty() ? QStringLiteral("none") : words.join(QStringLiteral(" | ")));
    if (line != m_loggedCards) {
      m_loggedCards = line;
      qInfo().noquote() << line;
    }
  });
}

void StartPage::selectRow(const start::Row& row) {
  m_row = row;
  start::saveRow(row);
  // A row chosen closes the add card (mitcad#2336).
  m_adding = false;
  if (!m_search->text().isEmpty()) {
    // A row chosen ends the search.
    const QSignalBlocker blocker(m_search);
    m_search->clear();
  }
  // Every choice logs its list or place, also one that changes nothing.
  if (row.kind == start::Row::Kind::Project) {
    m_loggedPlace.clear();
  } else {
    qInfo().noquote() << QStringLiteral("Start page filter: %1")
                             .arg(row.kind == start::Row::Kind::Pinned      ? QStringLiteral("pinned")
                                  : row.kind == start::Row::Kind::Community ? QStringLiteral("community")
                                                                            : QStringLiteral("all"));
    m_loggedList.clear();
  }
  rebuildList();
}

void StartPage::markRows() {
  // While the add card shows, its group's add row is what was chosen.
  const bool adding = m_adding;
  m_recentRow->setChecked(!adding && m_row.kind == start::Row::Kind::Recent);
  m_pinnedRow->setChecked(!adding && m_row.kind == start::Row::Kind::Pinned);
  if (m_communityRow != nullptr) {
    m_communityRow->setChecked(!adding && m_row.kind == start::Row::Kind::Community);
  }
  m_groups->setShown(!adding && m_row.kind == start::Row::Kind::Project ? m_row.root : QString(),
                     !adding && m_row.kind == start::Row::Kind::Cloud ? m_row.root : QString());
}

void StartPage::entryMoved(const QString& root, const QString& from, const QString& to) {
  m_moves.append(Move{m_readsStarted, root, from, to});
  bool listed = false;
  for (ProjectRow& project : m_projects) {
    listed = (sameRoot(project.root, root) && moveEntry(project, from, to)) || listed;
  }
  // The page at a moved folder, or in it, stays there.
  if (m_row.kind == start::Row::Kind::Project && sameRoot(m_row.root, root) &&
      (m_row.folder == from || m_row.folder.startsWith(from + QLatin1Char('/')))) {
    m_row.folder = to + m_row.folder.mid(from.size());
    start::saveRow(m_row);
  }
  // The tree's rows know their new folders before they are built again, so
  // that rebuildTree finds the ones the user folded and unfolded.
  if (!m_treeRoot.isEmpty() && sameRoot(m_treeRoot, root)) {
    const QString key = m_keys.value(m_treeRoot);
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      const QString folder = (*it)->data(0, kTreeFolderRole).toString();
      if (folder == from || folder.startsWith(from + QLatin1Char('/'))) {
        const QString now = to + folder.mid(from.size());
        (*it)->setData(0, kTreeFolderRole, now);
        (*it)->setData(0, kTreeKeyRole, placeKey(key, now));
      }
    }
    // Renamed, the folder shown is the same place, and rebuildTree leaves the
    // folds and the scroll position. Moved into another folder its row stands
    // elsewhere, and rebuildTree shows it there.
    if (m_treePlace && dirOf(from) == dirOf(to) &&
        (*m_treePlace == from || m_treePlace->startsWith(from + QLatin1Char('/')))) {
      m_treePlace = to + m_treePlace->mid(from.size());
    }
  }
  if (listed && isVisible()) {
    rebuildList();
  }
}

void StartPage::applyMoves(QVector<ProjectRow>& projects, quint64 serial) const {
  for (const Move& move : m_moves) {
    if (serial > move.reads) {
      continue; // begun after it
    }
    for (ProjectRow& project : projects) {
      if (sameRoot(project.root, move.root)) {
        moveEntry(project, move.from, move.to);
      }
    }
  }
}

void StartPage::loadProjects() {
  // Nothing read by this page yet: the projects as earlier reads found them
  // (the Projects panel's, the project picker's, another window's,
  // mitcad#5090; the last run's, mitcad#6128), shown at once and read again
  // behind them (mitcad#5750).
  if (!m_projectsRead && !m_shownEarlier) {
    m_shownEarlier = true;
    const ProjectsSettings settings = ProjectsSettings::load();
    const QJsonObject before = projectsReadBefore(settings.known, projectsDirectory(), settings.hidden);
    const auto count = before.value(QStringLiteral("projects")).toArray().size();
    if (count > 0) {
      qInfo().noquote() << QStringLiteral("Start page projects: shown from earlier reads, %1 projects, read again")
                               .arg(count);
      projectsRead(before, false);
    }
  }
  // The project the page shows: read alone, on a thread of its own beside
  // the whole read, so that a slow or large other project does not hold up
  // its designs as they are now (mitcad#5750), also when an earlier read
  // lists them already.
  if (m_row.kind == start::Row::Kind::Project && !m_readingFirst && QFileInfo(m_row.root).isDir()) {
    readShownFirst(m_row.root);
  }
  if (m_reading) {
    m_readAgain = true;
    return;
  }
  m_readAgain = false;
  readAll();
}

void StartPage::readShownFirst(const QString& root) {
  const QString session = m_host.session ? m_host.session() : QString();
  const QStringList known{root};
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("project_tree"),
      [known, session](const SyncControl&) { return readProjects(known, QString(), QStringList(), session); }, this);
  m_readingFirst = task;
  const quint64 serial = ++m_readsStarted;
  QElapsedTimer clock;
  clock.start();
  connect(task, &RemoteTask::finished, this, [this, task, root, clock, serial] {
    const QJsonObject answer = task->answer();
    const qint64 ms = clock.elapsed();
    task->deleteLater();
    m_readingFirst = nullptr;
    // A whole read that started after this one and ended first lists it
    // already, newer than this. One that started before (a design or a
    // folder removed or added meanwhile) is older: this read's rows go in
    // (mitcad#5824).
    if (m_wholeApplied > serial) {
      qInfo().noquote() << QStringLiteral("Start page projects: %1 read first in %2 ms, after the whole read")
                               .arg(root)
                               .arg(ms);
      return;
    }
    shownProjectRead(root, answer, ms, serial);
  });
  task->start();
}

void StartPage::shownProjectRead(const QString& root, const QJsonObject& answer, qint64 ms, quint64 serial) {
  QVector<ProjectRow> read = browsableProjects(spaces::withStartNames(projectRows(answer)));
  applyMoves(read, serial);
  const ProjectRow* row = findProject(read, root);
  if (row == nullptr) {
    // No project with versions there (gone, or unreadable): the whole read
    // that follows says what the page shows.
    qInfo().noquote() << QStringLiteral("Start page projects: %1 read first in %2 ms, not listed").arg(root).arg(ms);
    return;
  }
  ProjectRow merged = *row;
  // Whether it is one of the remembered projects (Remove from List), as
  // the whole read tells it.
  merged.known = false;
  for (const QString& known : ProjectsSettings::load().known) {
    merged.known = merged.known || sameRoot(known, root);
  }
  // In place of an earlier read's row, or beside the others, in the order
  // browsableProjects gives.
  QVector<ProjectRow> projects;
  for (const ProjectRow& other : std::as_const(m_projects)) {
    if (!sameRoot(other.root, root)) {
      projects << other;
    }
  }
  projects << merged;
  m_projects = browsableProjects(projects);
  m_keys = projectKeys(m_projects);
  // Newer than a whole read that started before it and ends later.
  m_firstApplied = serial;
  m_firstRoot = merged.root;
  qInfo().noquote() << QStringLiteral("Start page projects: %1 read first in %2 ms").arg(m_keys.value(merged.root)).arg(ms);
  m_groups->setProjects(m_projects, m_projectsRead);
  // A remembered folder that is gone: the project's top.
  if (m_row.kind == start::Row::Kind::Project && sameRoot(m_row.root, root)) {
    const start::Row shown = start::shownRow(m_row, m_projects);
    if (shown != m_row) {
      m_row = shown;
      start::saveRow(shown);
    }
  }
  rebuildList();
}

void StartPage::readAll() {
  // As the Projects panel and Open from Project list them, on a thread.
  const ProjectsSettings settings = ProjectsSettings::load();
  const QStringList known = settings.known;
  const QStringList hidden = settings.hidden;
  const QString folder = projectsDirectory();
  const QString session = m_host.session ? m_host.session() : QString();
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("project_tree"),
      [known, folder, hidden, session](const SyncControl&) { return readProjects(known, folder, hidden, session); },
      this);
  m_reading = task;
  const quint64 serial = ++m_readsStarted;
  // When it starts (mitcad#5824): a UI test waits for the whole read that
  // started after a change to end.
  qInfo().noquote() << QStringLiteral("Start page projects: reading all");
  QElapsedTimer clock;
  clock.start();
  connect(task, &RemoteTask::finished, this, [this, task, clock, serial] {
    const QJsonObject answer = task->answer();
    const qint64 ms = clock.elapsed();
    task->deleteLater();
    m_reading = nullptr;
    qInfo().noquote() << QStringLiteral("Start page projects: all read in %1 ms").arg(ms);
    // Where the time goes (mitcad#6128): each project's, and what of it was
    // read anew.
    qInfo().noquote() << QStringLiteral("Start page projects: read times: %1").arg(readTimesText(answer));
    projectsRead(answer, true, serial);
    if (m_readAgain) {
      loadProjects();
    }
  });
  task->start();
}

void StartPage::projectsRead(const QJsonObject& answer, bool complete, quint64 serial) {
  // Named as the Start page names them (mitcad#5502): a project made from a
  // git remote is its folder's name unless it has a display name, never
  // the remote's address or path.
  QVector<ProjectRow> projects = browsableProjects(spaces::withStartNames(projectRows(answer)));
  applyMoves(projects, serial);
  // The project shown, chosen after this read began (a newer read follows
  // that lists it): kept as it was read, not taken away meanwhile.
  if (m_readAgain && m_row.kind == start::Row::Kind::Project && findProject(projects, m_row.root) == nullptr) {
    if (const ProjectRow* kept = findProject(m_projects, m_row.root)) {
      projects << *kept;
      projects = browsableProjects(projects);
    }
  }
  // A project read on its own after this whole read started (mitcad#5824):
  // its rows are newer (a design or a folder removed or added since) and
  // stay; the whole read that follows lists them as they are then.
  if (complete && m_firstApplied > serial && !m_firstRoot.isEmpty()) {
    if (const ProjectRow* newer = findProject(m_projects, m_firstRoot)) {
      const ProjectRow kept = *newer;
      QVector<ProjectRow> merged;
      for (const ProjectRow& row : std::as_const(projects)) {
        if (!sameRoot(row.root, kept.root)) {
          merged << row;
        }
      }
      merged << kept;
      projects = browsableProjects(merged);
      qInfo().noquote() << QStringLiteral("Start page projects: %1 kept as read first, newer than this whole read")
                               .arg(kept.root);
    }
  }
  m_projects = projects;
  m_keys = projectKeys(m_projects);
  m_projectsRead = m_projectsRead || complete;
  if (complete) {
    m_wholeApplied = std::max(m_wholeApplied, serial);
    m_moves.removeIf([serial](const Move& move) { return move.reads < serial; });
  }
  const QString line = start::projectsLine(m_projects);
  if (line != m_loggedProjects) {
    m_loggedProjects = line;
    qInfo().noquote() << line;
  }
  // The groups' rows (mitcad#2336): the projects on this computer, the
  // working copies on their cloud projects' rows.
  m_groups->setProjects(m_projects, complete);
  // The listed git projects' background sync (mitcad#2348): all of them at
  // the page's show, else those that are due.
  if (complete && m_host.projectsListed) {
    m_host.projectsListed(m_projects, std::exchange(m_readForShow, false));
  }
  // A remembered project or folder that is gone: its top, or Recent. Only
  // from a whole read that no newer read follows: a project chosen while
  // this one ran (Open Project… remembers it first) is in the next one,
  // and the page keeps showing it (mitcad#5750).
  if (complete && !m_readAgain) {
    const start::Row shown = start::shownRow(m_row, m_projects);
    if (shown != m_row) {
      m_row = shown;
      start::saveRow(shown);
    }
  }
  // The place's contents as read now (logged again only when they changed).
  rebuildList();
}

void StartPage::showProject(const QString& root, const QString& folder) {
  // The designs' browser, not the tutorials, the add card or a search.
  if (m_tutorialsShown) {
    m_tutorialsShown = false;
    if (m_tutorialsPanel != nullptr) {
      m_tutorialsPanel->hide();
    }
    m_designsPanel->show();
    qInfo().noquote() << QStringLiteral("Start page section: designs");
  }
  start::Row chosen;
  chosen.kind = start::Row::Kind::Project;
  chosen.root = QDir::cleanPath(QDir::fromNativeSeparators(root));
  chosen.folder = folder;
  qInfo().noquote() << QStringLiteral("Start page project shown: %1%2")
                           .arg(logname::file(chosen.root),
                                folder.isEmpty() ? QString() : QStringLiteral(", folder %1").arg(logname::file(folder)));
  selectRow(chosen);
  // Read again behind what shows (a project just remembered, a design
  // added or removed since): the project first when it is not listed yet.
  // A hidden page reads them as it shows (showPage), with this row.
  if (!isHidden()) {
    loadProjects();
    logPlaces();
  }
}

std::pair<QString, QString> StartPage::shownProjectPlace() const {
  if (isHidden() || m_tutorialsShown || m_adding || m_row.kind != start::Row::Kind::Project ||
      !m_search->text().trimmed().isEmpty()) {
    return {};
  }
  const ProjectRow* project = findProject(m_projects, m_row.root);
  // Projects with versions in a repository of their own: those New Design
  // and Save put designs in (the Projects panel's selection does the same).
  if (project == nullptr || (project->kind != ProjectRow::Kind::Local && project->kind != ProjectRow::Kind::Cloud)) {
    return {};
  }
  return {project->root, m_row.folder};
}

void StartPage::setView(start::View view) {
  m_treeView->setChecked(view == start::View::Tree);
  m_folderView->setChecked(view == start::View::Cards);
  if (view != m_view) {
    m_view = view;
    start::saveView(view);
    // Each choice logs the view and the tree again.
    m_loggedView.clear();
    m_loggedTree.clear();
    m_loggedPlace.clear();
    rebuildList();
  }
}

void StartPage::rebuildTree(const ProjectRow& project) {
  const QString key = m_keys.value(project.root);
  const RowMarks marks = m_host.projectMarks ? m_host.projectMarks(project) : RowMarks();
  // The project's row as the left column has it: its one icon, its words
  // in the tooltip (mitcad#2336).
  const QString icon = spaces::projectIcon(project, marks);
  QStringList tip{project.name, spaces::kindText(project)};
  if (!marks.full.isEmpty() && project.kind != ProjectRow::Kind::Local) {
    tip << marks.full;
  }
  if (const QString remote = spaces::remoteText(project); !remote.isEmpty()) {
    tip << remote;
  }
  tip << QDir::toNativeSeparators(project.root);
  const QStringList folders = allFolders(project);
  const QString shape = QStringList{project.root, key, project.name, icon, tip.join(QLatin1Char('\n')),
                                    folders.join(QLatin1Char('\n'))}
                            .join(QChar(0x1f));
  // The folder shown is unfolded and scrolled to when it is chosen. Any later
  // build, such as the refresh after a rename, leaves the folds and the scroll
  // position, for a click that waited for the command.
  const bool sameProject = !m_treeRoot.isEmpty() && sameRoot(m_treeRoot, project.root);
  const bool newPlace = !sameProject || !m_treePlace || *m_treePlace != m_row.folder;
  const bool newRows = shape != m_treeShape;
  const int scroll = m_tree->verticalScrollBar()->value();
  QSet<QString> folded;
  m_treeBuilding = true;
  if (newRows) {
    // As Open from Project's folders (ProjectBrowser.cpp): the project's
    // row on top, its folders under it. Also while a row is held down: the
    // press itself chose its folder (currentItemChanged) or folded it, and
    // the release does nothing more, so no click is lost (mitcad#7274).
    // The folds stay while it is the same project.
    m_treeShape = shape;
    QStringList unfolded;
    if (sameProject) {
      for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
        if ((*it)->childCount() > 0) {
          const QString folder = (*it)->data(0, kTreeFolderRole).toString();
          if ((*it)->isExpanded()) {
            unfolded << folder;
          } else {
            folded.insert(folder);
          }
        }
      }
    }
    m_treeRoot = project.root;
    m_tree->clear();
    auto* top = new QTreeWidgetItem(m_tree);
    top->setText(0, project.name);
    top->setIcon(0, themeIcon(icon));
    top->setToolTip(0, tip.join(QLatin1Char('\n')));
    top->setData(0, kTreeFolderRole, QString());
    top->setData(0, kTreeKeyRole, placeKey(key, QString()));
    QHash<QString, QTreeWidgetItem*> items;
    items.insert(QString(), top);
    // allFolders is sorted, so a folder's parent comes before it.
    for (const QString& path : folders) {
      const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
      QTreeWidgetItem* parent = items.value(slash < 0 ? QString() : path.left(slash), top);
      auto* item = new QTreeWidgetItem(parent);
      item->setText(0, path.mid(slash + 1));
      item->setIcon(0, themeIcon(QStringLiteral("folder")));
      item->setToolTip(0, QDir::toNativeSeparators(QDir(project.root).filePath(path)));
      item->setData(0, kTreeFolderRole, path);
      item->setData(0, kTreeKeyRole, placeKey(key, path));
      items.insert(path, item);
    }
    for (const QString& path : std::as_const(unfolded)) {
      if (QTreeWidgetItem* item = items.value(path); item != nullptr && item->childCount() > 0) {
        item->setExpanded(true);
      }
    }
  }
  // The folder shown selected, and when it is a new place unfolded with every
  // folder above it. In new rows of the same place only what the user had not
  // folded is unfolded, also a folder that has just got its first one.
  QHash<QString, QTreeWidgetItem*> items;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    items.insert((*it)->data(0, kTreeFolderRole).toString(), *it);
  }
  // Only a folder with folders under it: an unfolded leaf would make Left
  // fold it instead of going to its parent.
  const QStringList way = QStringList{QString()} + start::openFolders(m_row.folder);
  for (const QString& folder : way) {
    if (QTreeWidgetItem* item = items.value(folder);
        item != nullptr && item->childCount() > 0 && (newPlace || (newRows && !folded.contains(folder)))) {
      item->setExpanded(true);
    }
  }
  if (QTreeWidgetItem* current = items.value(m_row.folder, items.value(QString()))) {
    if (m_tree->currentItem() != current) {
      // Qt scrolls to a new current row and unfolds the rows above it.
      const bool autoScroll = m_tree->hasAutoScroll();
      m_tree->setAutoScroll(autoScroll && newPlace);
      m_tree->setCurrentItem(current);
      m_tree->setAutoScroll(autoScroll);
    }
    if (newPlace) {
      m_tree->scrollToItem(current);
    }
  }
  if (newRows && !newPlace) {
    m_tree->doItemsLayout(); // the scroll bar's range, before its value
    m_tree->verticalScrollBar()->setValue(scroll);
  }
  if (newPlace) {
    // In a hidden tree nobody saw it: shown again at the next build.
    m_treePlace.reset();
    if (m_tree->isVisible()) {
      m_treePlace = m_row.folder;
    }
  }
  m_treeBuilding = false;
  logPlaces();
}

void StartPage::setCompact(bool compact) {
  m_cardsView->setChecked(!compact);
  m_listView->setChecked(compact);
  if (compact != m_compact) {
    m_compact = compact;
    QSettings().setValue(kCompactKey, compact);
    qInfo().noquote() << QStringLiteral("Start page view: %1").arg(compact ? QStringLiteral("list") : QStringLiteral("cards"));
    rebuildList();
  }
}

void StartPage::togglePin(const start::Card& card) {
  recent::setPinned(card.path, !card.pinned);
  qInfo().noquote() << QStringLiteral("Start page %1: %2")
                           .arg(card.pinned ? QStringLiteral("unpinned") : QStringLiteral("pinned"),
                                logname::file(card.key));
  // After the click that pinned it: its card goes.
  QTimer::singleShot(0, this, [this] {
    m_designs = recent::load();
    rebuildList();
  });
}

void StartPage::removeDesign(const start::Card& card) {
  recent::remove(card.path);
  qInfo().noquote() << QStringLiteral("Start page removed: %1").arg(logname::file(card.key));
  QTimer::singleShot(0, this, [this] {
    m_designs = recent::load();
    rebuildList();
  });
}

void StartPage::showCardMenu(start::Card card, const QPoint& global) {
  QMenu menu(this);
  QAction* open = menu.addAction(tr("Open"));
  open->setEnabled(!card.missing);
  QAction* pin = menu.addAction(card.pinned ? tr("Unpin") : tr("Pin"));
  // The folder that holds the design, as the Projects panel's Show in
  // Folder opens it (mitcad#5998); off when the file is not on this
  // computer.
  const QString folder = start::designFolder(card);
  QAction* show = menu.addAction(tr("Show in Folder"));
  show->setEnabled(!folder.isEmpty());
  // The design's versions without opening it (mitcad#8207), as the Projects
  // panel's entry; off when the file is not on this computer or in no
  // project with history.
  QAction* history = m_host.versionHistory ? menu.addAction(tr("Version History…")) : nullptr;
  if (history != nullptr) {
    history->setEnabled(!folder.isEmpty() && m_host.hasVersions && m_host.hasVersions(card.path));
  }
  // A project's design is not on the list to remove it from.
  QAction* remove = card.inProject ? nullptr : menu.addAction(tr("Remove from List"));
  // A Local or git project's design is renamed and deleted as in the
  // Projects panel (mitcad#5673).
  const bool editable = m_host.renameDesign && m_host.deleteDesign && start::designEditable(card, m_projects);
  QAction* rename = editable ? menu.addAction(tr("Rename…")) : nullptr;
  // Into another project, as the panel's (mitcad#6695).
  QAction* move = editable && m_host.moveDesign ? menu.addAction(tr("Move to Project…")) : nullptr;
  if (move != nullptr) {
    menu.setToolTipsVisible(true);
    move->setToolTip(tr("Moves the design into another project; this project's history keeps it"));
  }
  QAction* erase = editable ? menu.addAction(tr("Delete")) : nullptr;
  // A MitCad Cloud design's tags (mitcad#2387), edited in place on its card
  // by an Editor of the project.
  QAction* tags = nullptr;
  if (card.inProject && m_projectCard != nullptr && m_projectCard->isVisible() &&
      m_projectCard->design(card.path) != nullptr) {
    CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
    const spaces::Item* project = cloud != nullptr ? cloud->item(m_projectCard->projectId()) : nullptr;
    if (project != nullptr && project->editable()) {
      tags = menu.addAction(tr("Tags…"));
    }
  }
  // An entry that is off is logged with " (off)", as the Start tab's
  // project menus log theirs.
  QStringList entries;
  for (const QAction* entry : menu.actions()) {
    entries << entry->text() + (entry->isEnabled() ? QString() : QStringLiteral(" (off)"));
  }
  qInfo().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  if (m_host.menuShown) {
    m_host.menuShown(QStringLiteral("card"));
  }
  QAction* chosen = execMenu(&menu, global);
  if (chosen == nullptr) {
    return;
  }
  if (chosen == open) {
    choose(QStringLiteral("open %1").arg(card.name), [this, path = card.path] { m_host.open(path); });
  } else if (chosen == pin) {
    togglePin(card);
  } else if (chosen == show) {
    qInfo().noquote() << QStringLiteral("Start page: show in folder %1").arg(logname::file(card.key));
    openExternalUrl(QUrl::fromLocalFile(folder));
  } else if (chosen == history) {
    choose(QStringLiteral("version history of %1").arg(card.name),
           [this, path = card.path] { m_host.versionHistory(path); });
  } else if (chosen == remove) {
    removeDesign(card);
  } else if (chosen == tags) {
    editDesignTags(card);
  } else if (chosen == rename) {
    choose(QStringLiteral("rename %1").arg(card.name), [this, card] { renameProjectDesign(card); });
  } else if (chosen == move) {
    choose(QStringLiteral("move %1 to a project").arg(card.name), [this, card] { moveProjectDesign(card); });
  } else if (chosen == erase) {
    choose(QStringLiteral("delete %1").arg(card.name), [this, card] { deleteProjectDesign(card); });
  }
}

void StartPage::openOtherFile(const start::Card& card) {
  if (!m_host.openFile) {
    return;
  }
  choose(QStringLiteral("open file %1").arg(logname::file(card.key)), [this, path = card.path] { m_host.openFile(path); });
}

void StartPage::showFileMenu(start::Card card, const QPoint& global) {
  QMenu menu(this);
  QAction* open = menu.addAction(tr("Open"));
  open->setToolTip(opensOutsideText());
  const QString folder = start::designFolder(card);
  QAction* show = menu.addAction(tr("Show in Folder"));
  show->setEnabled(!folder.isEmpty());
  // Where the Projects panel renames and deletes files (mitcad#7844).
  const bool editable = m_host.renameDesign && m_host.deleteFile && start::designEditable(card, m_projects);
  QAction* rename = editable ? menu.addAction(tr("Rename…")) : nullptr;
  QAction* erase = editable ? menu.addAction(tr("Delete")) : nullptr;
  menu.setToolTipsVisible(true);
  QStringList entries;
  for (const QAction* entry : menu.actions()) {
    entries << entry->text() + (entry->isEnabled() ? QString() : QStringLiteral(" (off)"));
  }
  qInfo().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  if (m_host.menuShown) {
    m_host.menuShown(QStringLiteral("file"));
  }
  const QAction* chosen = execMenu(&menu, global);
  if (chosen == nullptr) {
    return;
  }
  if (chosen == open) {
    openOtherFile(card);
  } else if (chosen == show) {
    qInfo().noquote() << QStringLiteral("Start page: show in folder %1").arg(logname::file(card.key));
    openExternalUrl(QUrl::fromLocalFile(folder));
  } else if (chosen == rename) {
    choose(QStringLiteral("rename file %1").arg(logname::file(card.key)), [this, card] { renameProjectFile(card); });
  } else if (chosen == erase) {
    choose(QStringLiteral("delete file %1").arg(logname::file(card.key)), [this, card] { deleteProjectFile(card); });
  }
}

void StartPage::renameProjectFile(const start::Card& card) {
  if (!m_host.renameDesign || !start::designEditable(card, m_projects)) {
    return; // the project changed since it was offered
  }
  // The whole name, its extension too, as the Projects panel renames a file.
  FolderNaming naming;
  naming.object = QStringLiteral("startRenameFile");
  naming.title = tr("Rename File");
  naming.what = QStringLiteral("rename file");
  naming.key = card.key;
  naming.parent = dirOf(card.projectPath);
  naming.name = lastPart(card.projectPath);
  naming.file = true;
  const QPointer<StartPage> self(this); // the dialog's loop can end the page
  const std::optional<QString> now = askFolderName(naming, [&](const QString& path, QString* refused) {
    return path == card.projectPath || m_host.renameDesign(card.projectRoot, card.projectPath, path, refused);
  });
  if (!now || *now == card.projectPath || !self) {
    return;
  }
  if (!now->isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page file renamed: %1 to %2")
                             .arg(logname::file(card.key), logname::file(lastPart(*now)));
  }
  refresh();
}

void StartPage::deleteProjectFile(const start::Card& card) {
  const ProjectRow* project = findProject(m_projects, card.projectRoot);
  if (project == nullptr || !m_host.deleteFile || !start::designEditable(card, m_projects)) {
    return; // the project changed since it was offered
  }
  // The Projects panel's question and version, on a copy: the projects may be
  // read again while the question is open.
  const ProjectRow asked = *project;
  const QPointer<StartPage> self(this); // the question's loop can end the page
  if (m_host.deleteFile(asked, card.projectPath)) {
    qInfo().noquote() << QStringLiteral("Start page file deleted: %1").arg(logname::file(card.key));
  }
  if (self) {
    self->refresh();
  }
}

void StartPage::addProjectFiles(const QString& root, const QString& folder) {
  const ProjectRow* project = findProject(m_projects, root);
  if (project == nullptr || !m_host.addFiles || !start::foldersEditable(project->root, m_projects)) {
    return; // the project changed since it was offered
  }
  // Copied: the projects may be read again while the dialog is open.
  const QString projectRoot = project->root;
  const QString key = placeKey(m_keys.value(projectRoot), folder);
  const QPointer<StartPage> self(this); // the dialog's loop can end the page
  const bool added = m_host.addFiles(projectRoot, folder);
  if (!added || !self) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page files added: %1").arg(logname::file(key));
  // The page goes to the folder they are in, as to a new folder.
  if (m_view == start::View::Tree && m_row.kind == start::Row::Kind::Project && sameRoot(m_row.root, projectRoot)) {
    m_row.folder = folder;
    start::saveRow(m_row);
  }
  refresh();
}

void StartPage::renameProjectDesign(const start::Card& card) {
  const QPointer<StartPage> self(this); // the dialogs' loops can end the page
  QString typed = start::designBaseName(card);
  QString refusal;
  while (self) {
    // The name without .mitcad, selected; a refused name stays typed, the
    // refusal above it (mitcad#5673).
    QInputDialog dialog(this);
    dialog.setObjectName(QStringLiteral("startRenameDesign"));
    dialog.setWindowTitle(tr("Rename Design"));
    dialog.setInputMode(QInputDialog::TextInput);
    dialog.setLabelText(refusal.isEmpty() ? tr("Name:") : refusal + QStringLiteral("\n\n") + tr("Name:"));
    dialog.setTextValue(typed);
    if (auto* field = dialog.findChild<QLineEdit*>()) {
      field->selectAll();
    }
    qInfo().noquote() << QStringLiteral("Start page rename dialog: %1%2")
                             .arg(logname::file(card.key),
                                  refusal.isEmpty() ? QString() : QStringLiteral(" (asked again)"));
    prepareModal(&dialog);
    if (execDialog(&dialog) != QDialog::Accepted) {
      qInfo().noquote() << QStringLiteral("Start page rename cancelled: %1").arg(logname::file(card.key));
      return;
    }
    if (!self) {
      return;
    }
    typed = dialog.textValue();
    const QString to = start::renamedDesignPath(card, typed);
    if (to.isEmpty()) {
      // The Projects panel's words for a name that cannot be a file's.
      refusal = tr("“%1” cannot be a name: it may not be empty, start or end with a dot, or hold "
                   "/ \\ < > : \" | ? *.")
                    .arg(typed.trimmed());
      qInfo().noquote() << QStringLiteral("Start page rename refused: the name \"%1\"")
                               .arg(logname::file(typed.trimmed()));
      continue;
    }
    if (to == card.projectPath) {
      qInfo().noquote() << QStringLiteral("Start page rename: the same name");
      return;
    }
    QString nameRefused;
    const bool renamed = m_host.renameDesign(card.projectRoot, card.projectPath, to, &nameRefused);
    if (!renamed && !nameRefused.isEmpty()) {
      refusal = nameRefused;
      // The refusal's words hold the name and its folders.
      qInfo().noquote() << QStringLiteral("Start page rename refused: %1").arg(logname::text(nameRefused));
      continue;
    }
    if (renamed) {
      const QString now = QDir::cleanPath(QDir(card.projectRoot).filePath(to));
      movePin(card, now);
      qInfo().noquote() << QStringLiteral("Start page renamed: %1 to %2")
                               .arg(logname::file(card.key), logname::design(lastPart(to)));
    }
    break;
  }
  if (self) {
    self->refresh();
  }
}

void StartPage::deleteProjectDesign(const start::Card& card) {
  const QPointer<StartPage> self(this); // the question's loop can end the page
  // The Projects panel's question and version (MainWindow::deleteInProject).
  if (m_host.deleteDesign(card.projectRoot, card.projectPath)) {
    if (card.pinned) {
      recent::setPinned(card.path, false);
    }
    qInfo().noquote() << QStringLiteral("Start page deleted: %1").arg(logname::file(card.key));
  }
  if (self) {
    self->refresh();
  }
}

void StartPage::moveProjectDesign(const start::Card& card) {
  const QPointer<StartPage> self(this);
  m_host.moveDesign(card.projectRoot, card.projectPath, [self, card](const QString& file) {
    movePin(card, file);
    qInfo().noquote() << QStringLiteral("Start page moved: %1 to %2").arg(logname::file(card.key), logname::file(file));
    if (self) {
      self->refresh();
    }
  });
}

std::optional<start::Card> StartPage::draggedFrom(const QWidget* source, const QPoint& at) const {
  // Where the folders to drop on are shown: a project's place, no search.
  if (m_moving || !m_host.renameDesign || m_row.kind != start::Row::Kind::Project ||
      !m_search->text().trimmed().isEmpty()) {
    return std::nullopt;
  }
  start::Card card;
  if (source == m_tree->viewport()) {
    // A folder of the tree (mitcad#7844); the project's top row stays.
    const QTreeWidgetItem* item = m_tree->itemAt(at);
    const QString folder = item != nullptr ? item->data(0, kTreeFolderRole).toString() : QString();
    const ProjectRow* project = findProject(m_projects, m_row.root);
    if (folder.isEmpty() || project == nullptr || !m_host.renameFolder) {
      return std::nullopt;
    }
    card = start::folderCard(*project, m_keys.value(project->root), folder);
  } else if (source != m_tree) {
    const auto* pressed = static_cast<const RecentCard*>(source);
    if (pressed->starHitRect().contains(at)) {
      return std::nullopt;
    }
    card = pressed->design();
  }
  return start::designEditable(card, m_projects) ? std::optional<start::Card>(card) : std::nullopt;
}

bool StartPage::cardDragEvent(QWidget* source, QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseButtonPress: {
    const auto* press = static_cast<QMouseEvent*>(event);
    if (m_cardDrag.dragging()) {
      // Another button during the drag.
      endCardDrag(QStringLiteral("another button"));
      event->accept();
      return true;
    }
    m_cardDrag.release(); // an earlier press whose release never came
    if (press->button() == Qt::LeftButton) {
      if (const std::optional<start::Card> pressed = draggedFrom(source, press->position().toPoint())) {
        m_cardDrag.press(*pressed, press->globalPosition().toPoint());
      }
    }
    return false; // the card's or the tree's too: a click opens it or chooses the folder
  }
  case QEvent::MouseMove: {
    const auto* move = static_cast<QMouseEvent*>(event);
    if (!move->buttons().testFlag(Qt::LeftButton)) {
      // The button went up where no event told it.
      endCardDrag(QStringLiteral("the button is up"));
      m_cardDrag.release();
      return false;
    }
    const bool before = m_cardDrag.dragging();
    if (m_cardDrag.move(move->globalPosition().toPoint(), QApplication::startDragDistance())) {
      if (!before) {
        // No click any more, whatever the card is let go on.
        if (auto* button = qobject_cast<QAbstractButton*>(source)) {
          button->setDown(false);
        }
        qInfo().noquote() << QStringLiteral("Start page dragging %1").arg(logname::file(m_cardDrag.card().key));
      }
      setDragOver(dropFolderAt(move->globalPosition().toPoint()));
    }
    // The tree would choose the rows under the pointer, or begin a drag of
    // its own, with the few pixels before this one begins.
    if (m_cardDrag.taken() || (m_cardDrag.pressed() && source == m_tree->viewport())) {
      event->accept();
      return true;
    }
    return false;
  }
  case QEvent::MouseButtonRelease: {
    const auto* release = static_cast<QMouseEvent*>(event);
    if (release->button() != Qt::LeftButton) {
      return m_cardDrag.taken();
    }
    const bool taken = m_cardDrag.taken();
    const std::optional<QString> folder =
        m_cardDrag.dragging() ? dropFolderAt(release->globalPosition().toPoint()) : std::nullopt;
    const std::optional<start::Card> dragged = m_cardDrag.release();
    if (!taken) {
      return false;
    }
    event->accept();
    cardDragDone();
    if (dragged && folder) {
      // Later, so that the button's release is over before a question or a
      // refusal shows.
      TestSync::singleShot(0, this, [this, card = *dragged, folder = *folder] { moveToFolder(card, folder); });
    } else if (dragged) {
      qInfo().noquote() << QStringLiteral("Start page drop refused: %1").arg(logname::file(dragged->key));
    }
    return true;
  }
  case QEvent::ShortcutOverride:
  case QEvent::KeyPress:
    // The pressed card or the tree has the keyboard: Escape ends the drag,
    // nothing else.
    if (m_cardDrag.dragging() && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
      event->accept();
      if (event->type() == QEvent::KeyPress) {
        endCardDrag(QStringLiteral("Escape"));
      }
      return true;
    }
    return false;
  case QEvent::WindowBlocked:
  case QEvent::WindowDeactivate:
    // A dialog, or another window, takes the release.
    endCardDrag(QStringLiteral("another window"));
    return false;
  default:
    return false;
  }
}

std::optional<QString> StartPage::dropFolderAt(const QPoint& global) const {
  if (m_tree->isVisible()) {
    const QPoint at = m_tree->viewport()->mapFromGlobal(global);
    if (m_tree->viewport()->rect().contains(at)) {
      const QTreeWidgetItem* item = m_tree->itemAt(at);
      return item != nullptr ? std::optional<QString>(item->data(0, kTreeFolderRole).toString()) : std::nullopt;
    }
  }
  for (const auto* buttons : {&m_folderButtons, &m_crumbButtons}) {
    for (const auto& each : *buttons) {
      const QAbstractButton* button = each.first;
      // What is in sight: a folder button scrolled out of the list is none.
      if (button != nullptr && button->isVisible() &&
          button->visibleRegion().contains(button->mapFromGlobal(global))) {
        return button->property(kDropFolderProperty).toString();
      }
    }
  }
  return std::nullopt;
}

void StartPage::markDropFolder(const QString& folder, bool on) {
  QColor color = palette().color(QPalette::Highlight);
  color.setAlpha(80);
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->data(0, kTreeFolderRole).toString() == folder) {
      (*it)->setData(0, Qt::BackgroundRole, on ? QVariant(QBrush(color)) : QVariant());
    }
  }
  for (const auto* buttons : {&m_folderButtons, &m_crumbButtons}) {
    for (const auto& each : *buttons) {
      if (each.first != nullptr && each.first->property(kDropFolderProperty).toString() == folder) {
        each.first->setDown(on);
      }
    }
  }
}

void StartPage::setDragOver(const std::optional<QString>& folder) {
  // Only a folder that takes it: not the one it is in, nor a folder itself or
  // one below it.
  std::optional<QString> takes = folder;
  if (takes && start::movedPath(m_cardDrag.card(), m_row.root, *takes, m_projects).isEmpty()) {
    takes.reset();
  }
  const Qt::CursorShape shape = takes ? Qt::DragMoveCursor : Qt::ForbiddenCursor;
  if (!m_dragCursor) {
    m_dragCursor = true;
    QApplication::setOverrideCursor(shape);
  } else if (takes.has_value() != m_dragOver.has_value()) {
    QApplication::changeOverrideCursor(shape);
  }
  if (takes == m_dragOver) {
    return;
  }
  if (m_dragOver) {
    markDropFolder(*m_dragOver, false);
  }
  m_dragOver = takes;
  if (takes) {
    markDropFolder(*takes, true);
  }
}

void StartPage::endCardDrag(const QString& ending) {
  if (!m_cardDrag.dragging()) {
    m_cardDrag.cancel();
    return;
  }
  m_cardDrag.cancel();
  qInfo().noquote() << QStringLiteral("Start page drag ended without a drop: %1").arg(ending);
  cardDragDone();
}

void StartPage::cardDragDone() {
  if (m_dragOver) {
    markDropFolder(*m_dragOver, false);
    m_dragOver.reset();
  }
  if (std::exchange(m_dragCursor, false)) {
    QApplication::restoreOverrideCursor();
  }
}

void StartPage::moveToFolder(const start::Card& card, const QString& folder) {
  if (m_moving) {
    return;
  }
  const QString projectKey = m_keys.value(card.projectRoot);
  const QString place = placeKey(projectKey, folder);
  const bool isFolder = card.kind == start::Card::Kind::Folder;
  // By the projects as read last: what was dragged or the folder may have
  // gone meanwhile.
  const QString to = start::movedPath(card, card.projectRoot, folder, m_projects);
  if (to.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page drop refused: %1 on %2")
                             .arg(logname::file(card.key), logname::file(place));
    if (movesInto(card.projectPath, isFolder, folder)) {
      showNotice(isFolder ? tr("Nothing was moved: the folder is no longer in the project.")
                 : card.kind == start::Card::Kind::File
                     ? tr("Nothing was moved: the file or the folder is no longer in the project.")
                     : tr("Nothing was moved: the design or the folder is no longer in the project."),
                 false, true);
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page drag: %1 to %2").arg(logname::file(card.key), logname::file(place));
  const QPointer<StartPage> self(this); // the author's question can end the page
  m_moving = true;
  // The Projects panel's move: one version, the open windows follow it, and
  // a refusal (something of that name is there) is told by the window.
  const QString key = isFolder ? placeKey(projectKey, to) : projectKey + QLatin1Char('/') + to;
  const bool moved = (isFolder ? m_host.renameFolder : m_host.renameDesign)(card.projectRoot, card.projectPath, to, nullptr);
  if (moved) {
    movePin(card, QDir::cleanPath(QDir(card.projectRoot).filePath(to)));
    qInfo().noquote() << QStringLiteral("Start page moved: %1 to %2")
                             .arg(logname::file(card.key), logname::file(key));
  }
  if (self) {
    m_moving = false;
    if (moved && isFolder) {
      // The pins of the designs in it, and the page at it, follow.
      folderGone(card.projectRoot, card.projectPath, to, false);
    }
    refresh();
  }
}

bool StartPage::newFolderOffered(const QString& root) const {
  return static_cast<bool>(m_host.newFolder) && start::foldersEditable(root, m_projects);
}

void StartPage::showFolderMenu(QString root, QString folder, const QPoint& global) {
  // Only where the Projects panel offers New Folder: no menu elsewhere.
  const ProjectRow* project = findProject(m_projects, root);
  if (project == nullptr || !newFolderOffered(project->root)) {
    return;
  }
  const QString projectRoot = project->root;
  const QString key = placeKey(m_keys.value(projectRoot), folder);
  QMenu menu(this);
  QAction* newFolder = menu.addAction(tr("New Folder…"));
  newFolder->setToolTip(tr("A new folder in this folder"));
  // The Projects panel's (mitcad#7844), where the page shows other files.
  QAction* addFiles =
      m_view == start::View::Tree && m_host.addFiles ? menu.addAction(tr("Add Files…")) : nullptr;
  // The folder's own (mitcad#6695); the project's top row has none.
  QAction* rename = !folder.isEmpty() && m_host.renameFolder ? menu.addAction(tr("Rename…")) : nullptr;
  QAction* erase = !folder.isEmpty() && m_host.deleteFolder ? menu.addAction(tr("Delete")) : nullptr;
  qInfo().noquote() << QStringLiteral("Start page folder menu: %1").arg(logname::file(key));
  QStringList entries;
  for (const QAction* entry : menu.actions()) {
    entries << entry->text();
  }
  qInfo().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  if (m_host.menuShown) {
    m_host.menuShown(QStringLiteral("folder"));
  }
  const QAction* chosen = execMenu(&menu, global);
  if (chosen == nullptr) {
    return;
  }
  if (chosen == newFolder) {
    choose(QStringLiteral("new folder in %1").arg(logname::file(key)),
           [this, projectRoot, folder] { newProjectFolder(projectRoot, folder); });
  } else if (chosen == addFiles) {
    choose(QStringLiteral("add files to %1").arg(logname::file(key)),
           [this, projectRoot, folder] { addProjectFiles(projectRoot, folder); });
  } else if (chosen == rename) {
    choose(QStringLiteral("rename folder %1").arg(logname::file(key)),
           [this, projectRoot, folder] { renameProjectFolder(projectRoot, folder); });
  } else if (chosen == erase) {
    choose(QStringLiteral("delete folder %1").arg(logname::file(key)),
           [this, projectRoot, folder] { deleteProjectFolder(projectRoot, folder); });
  }
}

void StartPage::newProjectFolder(const QString& root, const QString& parent) {
  const ProjectRow* project = findProject(m_projects, root);
  if (project == nullptr || !newFolderOffered(project->root)) {
    return; // the project changed since it was offered
  }
  // Copied: the projects may be read again while the dialog is open.
  const QString projectRoot = project->root;
  const QString projectKey = m_keys.value(projectRoot);
  // The proposed name, free among what is in the folder on disk (as the
  // project picker's New Folder proposes it): New Folder, New Folder 2, …
  const QDir dir(parent.isEmpty() ? projectRoot : QDir(projectRoot).filePath(parent));
  FolderNaming naming;
  naming.object = QStringLiteral("startNewFolder");
  naming.title = tr("New Folder");
  naming.what = QStringLiteral("new folder");
  naming.key = placeKey(projectKey, parent);
  naming.parent = parent;
  naming.name = freeFolderName(
      tr("New Folder"), dir.entryList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot));
  const QPointer<StartPage> self(this); // the dialog's loop can end the page
  const std::optional<QString> made = askFolderName(naming, [&](const QString& path, QString* refused) {
    return m_host.newFolder(projectRoot, path, refused);
  });
  if (!made || !self) {
    return;
  }
  if (!made->isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page folder made: %1").arg(logname::file(placeKey(projectKey, *made)));
    // In Tree the new folder is selected: the page goes there (its row
    // shows once the projects are read again).
    if (m_view == start::View::Tree && m_row.kind == start::Row::Kind::Project && sameRoot(m_row.root, projectRoot)) {
      m_row.folder = *made;
      start::saveRow(m_row);
    }
  }
  refresh();
}

std::optional<QString> StartPage::askFolderName(
    const FolderNaming& naming, const std::function<bool(const QString& path, QString* refused)>& take) {
  const QPointer<StartPage> self(this); // the dialogs' loops can end the page
  QString typed = naming.name;
  QString refusal;
  while (self) {
    // The name selected; a refused name stays typed, the refusal above it
    // (as Rename… of a design card, mitcad#5673).
    QInputDialog dialog(this);
    dialog.setObjectName(naming.object);
    dialog.setWindowTitle(naming.title);
    dialog.setInputMode(QInputDialog::TextInput);
    dialog.setLabelText(refusal.isEmpty() ? tr("Name:") : refusal + QStringLiteral("\n\n") + tr("Name:"));
    dialog.setTextValue(typed);
    if (auto* field = dialog.findChild<QLineEdit*>()) {
      field->selectAll();
      if (const qsizetype dot = naming.file ? typed.lastIndexOf(QLatin1Char('.')) : -1; dot > 0) {
        // Another file keeps its extension while its name is typed over.
        // Once the dialog is shown: QInputDialog selects the whole text as it
        // shows itself.
        field->setObjectName(QStringLiteral("startRenameFileName"));
        TestSync::singleShot(0, field, [field, typed, dot] {
          if (field->text() == typed) {
            field->setSelection(0, static_cast<int>(dot));
          }
        });
      }
    }
    qInfo().noquote() << QStringLiteral("Start page %1 dialog: %2%3")
                             .arg(naming.what, logname::file(naming.key),
                                  refusal.isEmpty() ? QString() : QStringLiteral(" (asked again)"));
    prepareModal(&dialog);
    if (execDialog(&dialog) != QDialog::Accepted) {
      qInfo().noquote() << QStringLiteral("Start page %1 cancelled: %2").arg(naming.what, logname::file(naming.key));
      return std::nullopt;
    }
    if (!self) {
      return std::nullopt;
    }
    typed = dialog.textValue();
    const QString path = start::newFolderPath(naming.parent, typed);
    if (path.isEmpty()) {
      // The Projects panel's words for a name that cannot be a file's.
      refusal = tr("“%1” cannot be a name: it may not be empty, start or end with a dot, or hold "
                   "/ \\ < > : \" | ? *.")
                    .arg(typed.trimmed());
      qInfo().noquote() << QStringLiteral("Start page %1 refused: the name \"%2\"")
                               .arg(naming.what, logname::file(typed.trimmed()));
      continue;
    }
    QString nameRefused;
    if (take(path, &nameRefused)) {
      return path;
    }
    if (nameRefused.isEmpty()) {
      return QString(); // refused otherwise: told by the window
    }
    refusal = nameRefused;
    // The refusal's words hold the name and its folders.
    qInfo().noquote() << QStringLiteral("Start page %1 refused: %2").arg(naming.what, logname::text(nameRefused));
  }
  return std::nullopt;
}

void StartPage::renameProjectFolder(const QString& root, const QString& folder) {
  const ProjectRow* project = findProject(m_projects, root);
  if (project == nullptr || folder.isEmpty() || !m_host.renameFolder || !newFolderOffered(project->root)) {
    return; // the project changed since it was offered
  }
  // Copied: the projects may be read again while the dialog is open.
  const QString projectRoot = project->root;
  const QString projectKey = m_keys.value(projectRoot);
  FolderNaming naming;
  naming.object = QStringLiteral("startRenameFolder");
  naming.title = tr("Rename Folder");
  naming.what = QStringLiteral("rename folder");
  naming.key = placeKey(projectKey, folder);
  naming.parent = dirOf(folder);
  naming.name = lastPart(folder);
  const QPointer<StartPage> self(this); // the dialog's loop can end the page
  const std::optional<QString> now = askFolderName(naming, [&](const QString& path, QString* refused) {
    return path == folder || m_host.renameFolder(projectRoot, folder, path, refused);
  });
  if (!now || *now == folder || !self) {
    return;
  }
  if (!now->isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page folder renamed: %1 to %2")
                             .arg(logname::file(naming.key), logname::file(lastPart(*now)));
    folderGone(projectRoot, folder, *now, false);
  }
  refresh();
}

void StartPage::deleteProjectFolder(const QString& root, const QString& folder) {
  const ProjectRow* project = findProject(m_projects, root);
  if (project == nullptr || folder.isEmpty() || !m_host.deleteFolder || !newFolderOffered(project->root)) {
    return; // the project changed since it was offered
  }
  // The Projects panel's question and version (MainWindow::deleteInProject),
  // on a copy: the projects may be read again while the question is open.
  const ProjectRow asked = *project;
  const QString key = placeKey(m_keys.value(asked.root), folder);
  const QPointer<StartPage> self(this); // the question's loop can end the page
  const bool deleted = m_host.deleteFolder(asked, folder);
  if (!self) {
    return;
  }
  if (deleted) {
    qInfo().noquote() << QStringLiteral("Start page folder deleted: %1").arg(logname::file(key));
    folderGone(asked.root, folder, dirOf(folder), true);
  }
  refresh();
}

void StartPage::folderGone(const QString& root, const QString& folder, const QString& now, bool deleted) {
  const QString below = folder + QLatin1Char('/');
  // The pins of the designs in it.
  const QString was = QDir::cleanPath(QDir(root).filePath(folder)) + QLatin1Char('/');
  const QString is = QDir::cleanPath(QDir(root).filePath(now)) + QLatin1Char('/');
  const QStringList pinned = recent::pinnedPaths();
  for (const QString& path : pinned) {
    if (path.startsWith(was)) {
      recent::setPinned(path, false);
      if (!deleted) {
        recent::setPinned(is + path.mid(was.size()), true);
      }
    }
  }
  // The page at it, or in it.
  if (m_row.kind == start::Row::Kind::Project && sameRoot(m_row.root, root) &&
      (m_row.folder == folder || m_row.folder.startsWith(below))) {
    m_row.folder = deleted ? now : now + m_row.folder.mid(folder.size());
    start::saveRow(m_row);
  }
}

void StartPage::showTutorials() {
  if (!m_host.tutorials) {
    return;
  }
  if (m_tutorialsPanel == nullptr) {
    // In the designs' browser's place, on a panel of the same look; the
    // list reads its sources when it shows (TutorialChoice::showEvent).
    auto* panel = new StartPanel;
    panel->setObjectName(QStringLiteral("startPageTutorials"));
    auto* layout = new QVBoxLayout(panel);
    layout->setContentsMargins(18, 14, 18, 16);
    layout->setSpacing(12);
    layout->addWidget(m_host.tutorials([this] { showDesigns(); }), 1);
    panel->hide();
    m_middle->insertWidget(m_middle->indexOf(m_designsPanel) + 1, panel, 3);
    m_tutorialsPanel = panel;
  }
  m_tutorialsShown = true;
  setDropActive(false);
  m_designsPanel->hide();
  m_tutorialsPanel->show();
  // Every choice is logged, also one that changes nothing.
  qInfo().noquote() << QStringLiteral("Start page section: tutorials");
  logPlaces();
}

void StartPage::showDesigns() {
  m_tutorialsShown = false;
  if (m_tutorialsPanel != nullptr) {
    m_tutorialsPanel->hide();
  }
  m_designsPanel->show();
  qInfo().noquote() << QStringLiteral("Start page section: designs");
  // The designs' list as it is now (a tutorial may have saved one).
  m_loggedList.clear();
  refresh();
  logPlaces();
}

void StartPage::choose(const QString& what, const std::function<void()>& run) {
  qInfo().noquote() << QStringLiteral("Start page chosen: %1").arg(what);
  // Once the click is done: what it runs may open a dialog, or take the
  // page away.
  QTimer::singleShot(0, this, [run] { run(); });
}

void StartPage::buildCloudCard(QVBoxLayout* side) {
  // The Resources card's material, header and rows (mitcad#2322); no
  // decoration (UI conventions, Principles).
  auto* card = new StartPanel;
  card->setObjectName(QStringLiteral("startCloudCard"));
  card->setMinimumWidth(260);
  card->setMaximumWidth(360);
  auto* cardColumn = new QVBoxLayout(card);
  cardColumn->setContentsMargins(16, 16, 16, 16);
  cardColumn->setSpacing(8);
  auto* header = new QHBoxLayout;
  header->setContentsMargins(4, 0, 0, 0);
  header->setSpacing(8);
  // The icon and the title: while on, a click opens MitCad Cloud in the
  // browser, signed in (eventFilter).
  m_cloudHeader = new QWidget;
  m_cloudHeader->setObjectName(QStringLiteral("startCloudHeader"));
  auto* headerLink = new QHBoxLayout(m_cloudHeader);
  headerLink->setContentsMargins(0, 0, 0, 0);
  headerLink->setSpacing(8);
  headerLink->addWidget(new StartGlyph(QStringLiteral("cloud"), 24), 0, Qt::AlignVCenter);
  headerLink->addWidget(heading(tr("MitCad Cloud"), 1.3, QStringLiteral("startCloudTitle")), 0, Qt::AlignVCenter);
  m_cloudHeader->installEventFilter(this);
  header->addWidget(m_cloudHeader, 0, Qt::AlignVCenter);
  header->addStretch(1);
  m_cloudState = new StartStateMark(tr("On"));
  m_cloudState->setObjectName(QStringLiteral("startCloudState"));
  header->addWidget(m_cloudState, 0, Qt::AlignVCenter);
  cardColumn->addLayout(header);

  const auto dimLabel = [](const QString& text, const QString& name, double scale) {
    auto* label = new QLabel(text);
    label->setObjectName(name);
    label->setWordWrap(true);
    label->setFont(scaledFont(label, scale, false));
    setRoleStyleSheet(label, ColorRole::TextSecondary);
    return label;
  };

  // Off: what it brings, that nothing is contacted until it is turned on
  // and where it is turned off, Turn on MitCad Cloud and the terms.
  m_cloudOff = new QWidget;
  m_cloudOff->setObjectName(QStringLiteral("startCloudOff"));
  auto* offColumn = new QVBoxLayout(m_cloudOff);
  offColumn->setContentsMargins(0, 0, 0, 0);
  offColumn->setSpacing(8);
  m_cloudRows = new QWidget;
  m_cloudRows->setObjectName(QStringLiteral("startCloudRows"));
  auto* rowColumn = new QVBoxLayout(m_cloudRows);
  rowColumn->setContentsMargins(4, 0, 0, 0);
  rowColumn->setSpacing(4);
  const auto broughtRow = [rowColumn](const QString& iconName, const QString& text) {
    auto* row = new QHBoxLayout;
    row->setSpacing(8);
    row->addWidget(new StartGlyph(iconName, 16), 0, Qt::AlignVCenter);
    auto* label = new QLabel(text);
    label->setWordWrap(true);
    row->addWidget(label, 1, Qt::AlignVCenter);
    rowColumn->addLayout(row);
  };
  broughtRow(QStringLiteral("feedback"), tr("Feedback with files, no browser"));
  broughtRow(QStringLiteral("remote-open"), tr("Shared projects and libraries"));
  broughtRow(QStringLiteral("cloud-synced"), tr("Settings on every computer"));
  offColumn->addWidget(m_cloudRows);
  offColumn->addWidget(dimLabel(
      tr("MitCad does not connect to MitCad Cloud until you turn it on. You can turn it off again in Preferences."),
      QStringLiteral("startCloudNote"), 0.92));
  auto* turnOn = new CapsuleButton(tr("Turn on MitCad Cloud"), true);
  turnOn->setObjectName(QStringLiteral("startCloudTurnOn"));
  turnOn->setToolTip(tr("Connects MitCad to MitCad Cloud: you sign in once in your browser"));
  turnOn->setFocusPolicy(Qt::StrongFocus);
  turnOn->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  // Turning it on is the one connection, the sign-in, and the acceptance of
  // the terms: no tick box and no second confirmation (owner 23.11.2026).
  // The command turns the preference on and starts the sign-in.
  connect(turnOn, &QAbstractButton::clicked, this, [this] {
    choose(QStringLiteral("Turn on MitCad Cloud"), [this] { m_host.trigger(QStringLiteral("cloud.turn_on")); });
  });
  m_cloudTurnOn = turnOn;
  offColumn->addWidget(m_cloudTurnOn);
  m_cloudTerms = dimLabel(QString(), QStringLiteral("startCloudTerms"), 0.85);
  m_cloudTerms->setTextFormat(Qt::RichText);
  m_cloudTerms->setTextInteractionFlags(Qt::LinksAccessibleByMouse | Qt::LinksAccessibleByKeyboard);
  m_cloudTerms->setOpenExternalLinks(false);
  connect(m_cloudTerms, &QLabel::linkActivated, this, [this](const QString& link) {
    const bool terms = link == QLatin1String("terms");
    const QString service = m_host.cloudService ? m_host.cloudService() : QString();
    const QString url = terms ? cloudTermsUrl(service) : cloudPrivacyUrl(service);
    choose(terms ? QStringLiteral("Terms of Service") : QStringLiteral("Privacy Notice"), [this, url] {
      if (m_host.openUrl) {
        m_host.openUrl(url);
      }
    });
  });
  offColumn->addWidget(m_cloudTerms);
  cardColumn->addWidget(m_cloudOff);

  // On: the account, the storage as a bar, My Reports with its new replies
  // and Sign In… while connected without an account. The projects are the
  // page's groups (mitcad#2336): no Open from Cloud… here.
  m_cloudOn = new QWidget;
  m_cloudOn->setObjectName(QStringLiteral("startCloudOn"));
  auto* onColumn = new QVBoxLayout(m_cloudOn);
  onColumn->setContentsMargins(0, 0, 0, 0);
  onColumn->setSpacing(8);
  m_cloudAccount = dimLabel(QString(), QStringLiteral("startCloudAccount"), 0.92);
  m_cloudAccount->setTextFormat(Qt::PlainText); // an account's name as it is
  // One line beside Browse Community: a long name is cut, not wrapped, so the
  // card keeps its height (its activity rows stay in sight in a low window).
  m_cloudAccount->setWordWrap(false);
  m_cloudAccount->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
  // Browse Community on the account's line (mitcad#2978): the Community row
  // chosen, its gallery shown; on that line so the card grows no taller.
  auto* browse = new StartLink(tr("Browse Community"));
  browse->setObjectName(QStringLiteral("startCloudBrowseCommunity"));
  browse->setToolTip(tr("Publications shared in the MitCad Cloud community"));
  connect(browse, &QAbstractButton::clicked, this, [this] { browseCommunity(QStringLiteral("the cloud card")); });
  m_cloudBrowse = browse;
  // No taller than the account's line, so the card keeps its height.
  browse->setFixedHeight(std::max(m_cloudAccount->fontMetrics().height(), browse->fontMetrics().height()) + 2);
  auto* browseRow = new QHBoxLayout;
  browseRow->setContentsMargins(0, 0, 0, 0);
  browseRow->setSpacing(12);
  browseRow->addWidget(m_cloudAccount, 1, Qt::AlignLeft | Qt::AlignVCenter);
  browseRow->addWidget(browse, 0, Qt::AlignRight | Qt::AlignVCenter);
  onColumn->addLayout(browseRow);
  // The storage the account's projects use, as a bar with its words.
  m_cloudUsage = new QWidget;
  m_cloudUsage->setObjectName(QStringLiteral("startCloudUsage"));
  auto* usageColumn = new QVBoxLayout(m_cloudUsage);
  usageColumn->setContentsMargins(0, 2, 0, 2);
  usageColumn->setSpacing(4);
  auto* usageBar = new QProgressBar;
  usageBar->setObjectName(QStringLiteral("startCloudUsageBar"));
  usageBar->setTextVisible(false);
  usageBar->setFixedHeight(6);
  usageBar->setRange(0, 1000);
  usageBar->setAccessibleName(tr("MitCad Cloud storage"));
  usageColumn->addWidget(usageBar);
  m_cloudUsageText = dimLabel(QString(), QStringLiteral("startCloudUsageText"), 0.85);
  usageColumn->addWidget(m_cloudUsageText);
  m_cloudUsage->hide();
  onColumn->addWidget(m_cloudUsage);
  // The account's activity on its own things (mitcad#2347,
  // StartActivity.hpp): shown only while signed in with an account.
  StartActivity::Host activityHost;
  activityHost.activity = m_host.activity;
  activityHost.choose = [this](const QString& what, const std::function<void()>& run) { choose(what, run); };
  activityHost.openInCloud = m_host.openInCloud;
  activityHost.changed = [this] {
    fitSideSoon();
    logPlaces();
  };
  m_activity = new StartActivity(std::move(activityHost));
  onColumn->addWidget(m_activity);
  // Its entries' places again when it moves (Browse Community shown above
  // it once the cloud is on, mitcad#2978).
  new PlaceWatcher(m_activity, [this] { logPlaces(); });
  // My Reports, with the number of new replies.
  auto* reports = new StartLink(tr("My Reports"));
  reports->setObjectName(QStringLiteral("startCloudReports"));
  reports->setToolTip(tr("The reports you sent to MitCad Cloud, their status and the replies"));
  connect(reports, &QAbstractButton::clicked, this,
          [this] { choose(QStringLiteral("My Reports"), [this] { m_host.trigger(QStringLiteral("help.my_reports")); }); });
  m_cloudOpen = reports;
  auto* reportsRow = new QHBoxLayout;
  reportsRow->setContentsMargins(0, 0, 0, 0);
  reportsRow->setSpacing(4);
  reportsRow->addWidget(reports, 0, Qt::AlignLeft | Qt::AlignVCenter);
  reportsRow->addStretch(1);
  onColumn->addLayout(reportsRow);
  auto* buttons = new QHBoxLayout;
  buttons->setSpacing(8);
  const auto cloudButton = [this, buttons](const QString& text, const QString& name, const QString& id,
                                           const QString& tooltip) {
    auto* button = new CapsuleButton(text);
    button->setObjectName(name);
    button->setToolTip(tooltip);
    button->setFocusPolicy(Qt::StrongFocus);
    connect(button, &QAbstractButton::clicked, this,
            [this, text, id] { choose(plain(text), [this, id] { m_host.trigger(id); }); });
    buttons->addWidget(button);
    return button;
  };
  m_cloudSignIn = cloudButton(tr("Sign In…"), QStringLiteral("startCloudSignIn"), QStringLiteral("cloud.sign_in"),
                              tr("Signs in to MitCad Cloud with an account in your browser"));
  buttons->addStretch(1);
  onColumn->addLayout(buttons);
  cardColumn->addWidget(m_cloudOn);

  side->addWidget(card);
  m_cloudCard = card;
  // Turned on or off here, in Send Feedback or in Preferences.
  connect(&CloudConsent::instance(), &CloudConsent::enabledChanged, this, [this] { fillCloud(); });
  fillCloud();
}

void StartPage::cloudNoticesChanged() { fillCloud(); }

void StartPage::cloudActivityArrived() {
  if (m_activity != nullptr && !isHidden()) {
    m_activity->notificationArrived();
  }
}

void StartPage::cloudAccountChanged() {
  if (m_activity != nullptr) {
    m_activity->accountChanged();
  }
  fillCloud();
  fillCommunity();
  if (m_community != nullptr) {
    m_community->accountChanged();
  }
  // The cloud groups for the account now (mitcad#2336): fetched while the
  // page shows, else at its next show; none signed out.
  watchSpaces();
  if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr) {
    if (!isHidden() || !cloud->available()) {
      cloud->load();
    }
  }
  m_groups->rebuild();
}

void StartPage::fillCloud() {
  if (m_cloudCard == nullptr) {
    return;
  }
  const bool on = cloudEnabled();
  // Signed in with an account, or connected as the app's own identity (the
  // reports without an account): on means connected (CloudConsent.hpp).
  const QString account = on && m_host.cloudAccount ? m_host.cloudAccount() : QString();
  const bool appIdentity = on && account.isEmpty() && m_host.cloudAppIdentity && m_host.cloudAppIdentity();
  m_cloudState->setVisible(on);
  m_cloudHeader->setCursor(on ? Qt::PointingHandCursor : Qt::ArrowCursor);
  m_cloudHeader->setToolTip(on ? tr("Opens MitCad Cloud in your browser, signed in") : QString());
  m_cloudOff->setVisible(!on);
  m_cloudOn->setVisible(on);
  m_cloudAccount->setText(!account.isEmpty() ? tr("Signed in as %1").arg(account)
                                             : tr("Connected without an account"));
  m_cloudSignIn->setVisible(appIdentity);
  // Browse Community while on, where the window has the community.
  m_cloudBrowse->setVisible(on && m_host.community && m_host.community() != nullptr);
  // My Reports and its new replies.
  const int replies = m_host.cloudNotices ? m_host.cloudNotices() : 0;
  m_cloudOpen->setText(replies > 0 ? tr("My Reports · %n new reply(s)", nullptr, replies) : tr("My Reports"));
  m_cloudOpen->updateGeometry();
  // The storage of the group that holds the account's quota.
  spaces::Usage usage;
  QString usageWhere;
  if (CloudSpaces* cloud = on && m_host.spaces ? m_host.spaces() : nullptr) {
    for (const spaces::Group& group : cloud->groups()) {
      if (group.usage.known()) {
        usage = group.usage;
        usageWhere = group.title;
        break;
      }
    }
  }
  m_cloudUsage->setVisible(on && usage.known());
  if (usage.known()) {
    auto* bar = m_cloudUsage->findChild<QProgressBar*>(QStringLiteral("startCloudUsageBar"));
    const double share = usage.limit > 0 ? std::clamp(double(usage.used) / double(usage.limit), 0.0, 1.0) : 0.0;
    bar->setValue(static_cast<int>(share * 1000.0 + 0.5));
    bar->setToolTip(spaces::usageTip(usage, usageWhere));
    m_cloudUsageText->setText(tr("Storage: %1").arg(spaces::usageText(usage)));
    m_cloudUsageText->setToolTip(spaces::usageTip(usage, usageWhere));
    setRoleStyleSheet(m_cloudUsageText, spaces::nearlyFull(usage) ? ColorRole::WarningText : ColorRole::TextSecondary);
  }
  // The activity: hidden, and nothing kept, while off or without an account.
  m_activity->refill();
  // The links in the accent, as the page's other links (StartLink).
  const QString accent = accentColor(palette()).name();
  const auto link = [&accent](const char* href, const QString& text) {
    return QStringLiteral("<a href=\"%1\" style=\"color: %2;\">%3</a>")
        .arg(QString::fromLatin1(href), accent, text.toHtmlEscaped());
  };
  m_cloudTerms->setText(tr("Turning it on signs you in and accepts the %1; see the %2.")
                            .arg(link("terms", tr("Terms of Service")), link("privacy", tr("Privacy Notice"))));
  fitSideSoon();
  if (isHidden()) {
    return;
  }
  QString line = !on                ? QStringLiteral("off")
                 : !account.isEmpty() ? QStringLiteral("on, signed in")
                                      : QStringLiteral("on, without an account");
  if (!on && m_cloudRows->isHidden()) {
    line += QStringLiteral(" (no rows)");
  }
  if (line != m_loggedCloud) {
    m_loggedCloud = line;
    qInfo().noquote() << QStringLiteral("Start page cloud: %1").arg(line);
  }
  logPlaces();
}

void StartPage::fitSideSoon() {
  if (m_resources == nullptr || m_sideFitQueued) {
    return;
  }
  m_sideFitQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_sideFitQueued = false;
    fitSide();
  });
}

void StartPage::fitSide() {
  if (m_resources == nullptr || isHidden()) {
    return;
  }
  // The right column must not make the page taller than the window: where
  // it does not fit, the MitCad Cloud card's three rows are left out first
  // (mitcad#2322), then the Resources' lines, their titles alone
  // (mitcad#5502: in the Docked layout's lower view the page scrolled a few
  // pixels for them). Each height is the one with everything shown, whether
  // it shows now or not, so that leaving a part out does not change the
  // answer.
  const int room =
      m_scroll->viewport()->height() - m_resources->mapTo(m_scroll->widget(), QPoint(0, 0)).y() - kBodyMargin;
  int linesLeftOut = 0;
  for (QAbstractButton* tile : std::as_const(m_resourceTiles)) {
    if (static_cast<StartTile*>(tile)->titleOnly()) {
      linesLeftOut += StartTile::resourceHeight(false) - StartTile::resourceHeight(true);
    }
  }
  const int resources = m_resources->layout()->totalSizeHint().height() + linesLeftOut;
  // The cloud card under it with the room between: with its rows while off
  // (only the contents while off have them).
  int cloud = 0;
  int rows = 0;
  const bool off = m_cloudCard != nullptr && !m_cloudOff->isHidden();
  if (m_cloudCard != nullptr && !m_cloudCard->isHidden()) {
    QLayout* layout = m_cloudCard->layout();
    const int width = std::max(m_cloudCard->width(), m_cloudCard->minimumWidth());
    cloud = kSideGap +
            (layout->hasHeightForWidth() ? layout->totalHeightForWidth(width) : layout->totalSizeHint().height());
    if (off) {
      const QLayout* rowLayout = m_cloudRows->layout();
      rows = (rowLayout->hasHeightForWidth() ? rowLayout->totalHeightForWidth(width)
                                             : rowLayout->totalSizeHint().height()) +
             m_cloudOff->layout()->spacing();
      if (m_cloudRows->isHidden()) {
        cloud += rows;
      }
    }
  }
  const bool titlesOnly = resources + cloud - rows > room;
  if (titlesOnly != (linesLeftOut > 0)) {
    for (QAbstractButton* tile : std::as_const(m_resourceTiles)) {
      static_cast<StartTile*>(tile)->setTitleOnly(titlesOnly);
    }
    qInfo().noquote() << QStringLiteral("Start page resources: %1")
                             .arg(titlesOnly ? QStringLiteral("titles only") : QStringLiteral("with their lines"));
    logPlaces();
  }
  if (off) {
    const bool fits = resources + cloud <= room;
    if (fits == m_cloudRows->isHidden()) {
      m_cloudRows->setVisible(fits);
      fillCloud(); // the state's line says whether the rows show
    }
  }
}

void StartPage::logScroll() {
  if (!isVisible()) {
    return;
  }
  const int range = m_scroll->verticalScrollBar()->maximum() - m_scroll->verticalScrollBar()->minimum();
  const QString line = range > 0 ? QStringLiteral("Start page vertical scroll: %1 px").arg(range)
                                 : QStringLiteral("Start page vertical scroll: none");
  if (line != m_loggedScroll) {
    m_loggedScroll = line;
    qInfo().noquote() << line;
  }
  // The designs' list's own (mitcad#6967), while it shows.
  if (!m_listScroll->isVisible()) {
    return;
  }
  const QScrollBar* list = m_listScroll->verticalScrollBar();
  const int listRange = list->maximum() - list->minimum();
  const QString listLine = listRange > 0 ? QStringLiteral("Start page list scroll: %1 px").arg(listRange)
                                         : QStringLiteral("Start page list scroll: none");
  if (listLine != m_loggedListScroll) {
    m_loggedListScroll = listLine;
    qInfo().noquote() << listLine;
  }
}

// ---------------------------------------------------------------------------
// The project groups (mitcad#2336)

void StartPage::buildGroups(QVBoxLayout* rows, QVBoxLayout* right) {
  StartGroups::Host host;
  host.spaces = m_host.spaces;
  host.marks = m_host.projectMarks;
  host.chooseProject = [this](const QString& root) {
    start::Row row;
    row.kind = start::Row::Kind::Project;
    row.root = root;
    m_adding = false;
    selectRow(row);
  };
  host.chooseCloud = [this](const QString& id) { chooseCloud(id); };
  host.add = [this](const spaces::Group& group, const QString& parentId) { openAddCard(group, parentId); };
  host.moveToCloud = [this](const QString& root) {
    choose(QStringLiteral("Move to MitCad Cloud"), [this, root] {
      if (m_host.moveToCloud) {
        m_host.moveToCloud(root);
      }
    });
  };
  host.sync = [this](const QString& root) {
    choose(QStringLiteral("Sync Now"), [this, root] {
      if (m_host.syncProject) {
        m_host.syncProject(root);
      }
    });
  };
  host.renameProject = [this](const QString& root, const QString& name, QString* problem) {
    if (!m_host.renameProject || !m_host.renameProject(root, name, problem)) {
      return false;
    }
    loadProjects();
    return true;
  };
  host.removeFromList = [this](const QString& root) {
    if (m_host.removeFromList) {
      m_host.removeFromList(root);
    }
    loadProjects();
  };
  host.removeWorkingCopy = [this](const QString& root, const QString& name) {
    choose(QStringLiteral("Remove from This Computer"), [this, root, name] {
      if (m_host.removeWorkingCopy) {
        m_host.removeWorkingCopy(root, name);
      }
      loadProjects();
    });
  };
  host.rights = [this](const QString& root) {
    choose(QStringLiteral("Rights"), [this, root] {
      if (m_host.cloudRights) {
        m_host.cloudRights(root);
      }
    });
  };
  host.viewOnWeb = [this](const QString& id) { viewOnWeb(id); };
  host.downloadCopy = [this](const QString& id) { downloadCopy(id); };
  host.notice = [this](const QString& text, bool undo, bool error) { showNotice(text, undo, error); };
  host.placesChanged = [this] { logPlaces(); };
  host.menuShown = m_host.menuShown;
  m_groups = new StartGroups(std::move(host));
  // After Pinned, before the column's stretch.
  rows->insertWidget(rows->count() - 1, m_groups);

  // The notice of the last change at the right column's top: its words,
  // Undo for a move, rename or delete, and the close mark.
  m_notice = new QWidget;
  m_notice->setObjectName(QStringLiteral("startPageNotice"));
  auto* noticeRow = new QHBoxLayout(m_notice);
  noticeRow->setContentsMargins(10, 6, 6, 6);
  noticeRow->setSpacing(8);
  m_noticeText = new QLabel;
  m_noticeText->setObjectName(QStringLiteral("startPageNoticeText"));
  m_noticeText->setWordWrap(true);
  m_noticeText->setTextFormat(Qt::PlainText);
  noticeRow->addWidget(m_noticeText, 1);
  auto* undo = new StartLink(tr("Undo"));
  undo->setObjectName(QStringLiteral("startPageNoticeUndo"));
  undo->setToolTip(tr("Undoes the last move, rename or delete"));
  m_noticeUndo = undo;
  connect(m_noticeUndo, &QAbstractButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Start page notice: undo");
    CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
    if (cloud == nullptr) {
      return;
    }
    m_noticeUndo->hide();
    cloud->undo([this](const QString& error, bool) {
      if (!error.isEmpty()) {
        showNotice(error, false, true);
      }
    });
  });
  noticeRow->addWidget(m_noticeUndo, 0, Qt::AlignVCenter);
  auto* close = new QToolButton;
  close->setObjectName(QStringLiteral("startPageNoticeClose"));
  close->setIcon(themeIcon(QStringLiteral("dismiss")));
  close->setIconSize(uiIconSize(16, 16));
  close->setAutoRaise(true);
  close->setToolTip(tr("Closes the notice"));
  close->setAccessibleName(tr("Close"));
  m_noticeClose = close;
  connect(close, &QToolButton::clicked, this, [this] {
    m_notice->hide();
    logPlaces();
  });
  noticeRow->addWidget(close, 0, Qt::AlignVCenter);
  m_notice->setAutoFillBackground(true);
  m_notice->hide();
  right->addWidget(m_notice);

  // The search's projects and folders (in the right column's list side,
  // above its designs).
  m_found = new QWidget;
  m_found->setObjectName(QStringLiteral("startPageFound"));
  auto* foundColumn = new QVBoxLayout(m_found);
  foundColumn->setContentsMargins(0, 0, 0, 0);
  foundColumn->setSpacing(4);
  m_found->hide();

  // The add card of a group.
  StartAddCard::Host card;
  card.spaces = m_host.spaces;
  card.community = m_host.community;
  card.made = [this](const QString& root, const QJsonObject& answer) {
    if (m_host.projectMade) {
      m_host.projectMade(root, answer);
    }
    loadProjects();
  };
  card.cloned = [this](const QString& root) {
    if (m_host.projectCloned) {
      m_host.projectCloned(root);
    }
    loadProjects();
  };
  card.openFolder = [this](const QString& folder) {
    if (m_host.openProjectFolder) {
      m_host.openProjectFolder(folder);
    }
    loadProjects();
  };
  card.moreOptions = [this] {
    choose(QStringLiteral("New Project dialog"), [this] {
      if (m_host.newProjectDialog) {
        m_host.newProjectDialog();
      }
    });
  };
  card.closed = [this] {
    closeAddCard();
    // A chat the publish form's Suggest with AI showed goes with the form.
    if (m_host.aiDone) {
      m_host.aiDone();
    }
  };
  card.placesChanged = [this] { logPlaces(); };
  // The publish form's Suggest with AI (mitcad#2609).
  card.aiReady = m_host.aiReady;
  card.aiCheck = m_host.aiCheck;
  card.aiSuggest = m_host.aiSuggest;
  m_addCard = new StartAddCard(std::move(card));
  m_addCard->hide();
  // Its buttons moved (a row shown above them): in sight again
  // (eventFilter, revealAddCardSoon).
  m_addCard->primaryButton()->installEventFilter(this);

  // A cloud project that is not on this computer: its name, where it is,
  // and Open (it is downloaded then).
  m_cloudOnly = new QWidget;
  m_cloudOnly->setObjectName(QStringLiteral("startPageCloudOnly"));
  auto* onlyColumn = new QVBoxLayout(m_cloudOnly);
  onlyColumn->setContentsMargins(0, 0, 0, 0);
  onlyColumn->setSpacing(10);
  m_cloudOnlyText = new QLabel;
  m_cloudOnlyText->setObjectName(QStringLiteral("startPageCloudOnlyText"));
  m_cloudOnlyText->setWordWrap(true);
  m_cloudOnlyText->setTextFormat(Qt::PlainText);
  onlyColumn->addWidget(m_cloudOnlyText);
  auto* open = new CapsuleButton(tr("Open"), true);
  open->setObjectName(QStringLiteral("startPageCloudOnlyOpen"));
  open->setToolTip(tr("Downloads the project to this computer and opens it"));
  open->setFocusPolicy(Qt::StrongFocus);
  m_cloudOnlyOpen = open;
  connect(open, &QAbstractButton::clicked, this, [this] {
    CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
    if (cloud == nullptr || m_row.kind != start::Row::Kind::Cloud) {
      return;
    }
    const QString id = m_row.root;
    choose(QStringLiteral("open %1").arg(cloud->placeName(id)), [this, cloud, id] {
      m_cloudOnlyOpen->setEnabled(false);
      cloud->open(id, [this](const QString& error, bool) {
        m_cloudOnlyOpen->setEnabled(true);
        if (!error.isEmpty()) {
          showNotice(error, false, true);
        }
        loadProjects();
      });
    });
  });
  auto* openRow = new QHBoxLayout;
  openRow->addWidget(m_cloudOnlyOpen);
  openRow->addStretch(1);
  onlyColumn->addLayout(openRow);
  onlyColumn->addStretch(1);
  m_cloudOnly->hide();

  watchSpaces();
  // Turned on or off (the window's cloud follows first): the cloud groups
  // fetched while the page shows, or gone.
  connect(&CloudConsent::instance(), &CloudConsent::enabledChanged, this, [this] {
    TestSync::singleShot(0, this, [this] {
      watchSpaces();
      if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr; cloud != nullptr && !isHidden()) {
        cloud->load();
      }
      m_groups->rebuild();
    });
  });
}

void StartPage::watchSpaces() {
  // The window's cloud is made after the page may be: followed once it is.
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr || cloud == m_watchedSpaces) {
    return;
  }
  m_watchedSpaces = cloud;
  // What was fetched changed: the rows again, and the right column when it
  // shows a cloud project or the search.
  connect(cloud, &CloudSpaces::changed, this, [this] {
    if (m_projectCard != nullptr && m_projectCard->isVisible()) {
      m_projectCard->refresh();
    }
    m_groups->rebuild();
    fillCloud(); // the card's storage bar
    if (!isHidden() && (m_row.kind == start::Row::Kind::Cloud || !m_search->text().trimmed().isEmpty())) {
      rebuildList();
    }
    // A publish or move form that waited for its group (mitcad#2480,
    // mitcad#2486).
    showPendingForm();
  });
  connect(cloud, &CloudSpaces::notice, this,
          [this](const QString& text, bool undo, bool error) { showNotice(text, undo, error); });
}

bool StartPage::showAdding() {
  if (!m_adding) {
    m_addCard->hide();
    return false;
  }
  m_title->hide();
  rebuildPlace(nullptr, {});
  showCards({});
  m_listScroll->hide();
  m_cloudOnly->hide();
  if (m_community != nullptr) {
    m_community->hide();
  }
  m_addCard->show();
  m_loggedList.clear();
  m_loggedPlace.clear();
  logPlaces();
  return true;
}

bool StartPage::showCloudProject() {
  if (m_row.kind != start::Row::Kind::Cloud || !m_search->text().trimmed().isEmpty()) {
    m_cloudOnly->hide();
    return false;
  }
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  // Opened meanwhile: its working copy's designs as any project's.
  if (const ProjectRow* copy = m_groups->workingCopy(m_row.root)) {
    m_row.kind = start::Row::Kind::Project;
    m_row.root = copy->root;
    m_row.folder.clear();
    start::saveRow(m_row);
    m_cloudOnly->hide();
    markRows();
    return false;
  }
  m_title->hide();
  rebuildPlace(nullptr, {});
  showCards({});
  m_listScroll->hide();
  const spaces::Item* item = cloud != nullptr ? cloud->item(m_row.root) : nullptr;
  QString text;
  if (item == nullptr) {
    text = cloud != nullptr && cloud->loading() ? tr("Reading MitCad Cloud…")
                                                : tr("This project is no longer in MitCad Cloud, or not shared with you.");
  } else {
    text = QStringLiteral("%1\n%2\n%3").arg(item->name, cloud->pathText(item->id),
                                            tr("In MitCad Cloud only: opened, it is downloaded to this computer."));
  }
  m_cloudOnlyText->setText(text);
  m_cloudOnlyOpen->setVisible(item != nullptr);
  // Its card above it, as a working copy's.
  if (item != nullptr) {
    m_projectCard->showProject(item->id, QString());
  }
  m_cloudOnly->show();
  const QString line = QStringLiteral("Start page cloud project: %1").arg(item != nullptr ? item->name : QStringLiteral("not listed"));
  if (line != m_loggedList) {
    m_loggedList = line;
    qInfo().noquote() << line;
  }
  m_loggedPlace.clear();
  logPlaces();
  return true;
}

void StartPage::showFound(const QString& search) {
  for (const auto& found : std::as_const(m_foundButtons)) {
    if (found.first) {
      found.first->removeEventFilter(this);
      found.first->hide();
      found.first->deleteLater();
    }
  }
  m_foundButtons.clear();
  clearLayout(m_found->layout());
  if (search.isEmpty()) {
    m_found->hide();
    m_loggedFound.clear();
    return;
  }
  QStringList words;
  const auto addFound = [this, &words](const QString& icon, const QString& name, const QString& where,
                                       const std::function<void()>& run) {
    auto* button = new QToolButton;
    button->setObjectName(QStringLiteral("startPageFoundRow"));
    button->setText(where.isEmpty() ? name : QStringLiteral("%1  —  %2").arg(name, where));
    button->setIcon(themeIcon(icon));
    button->setIconSize(uiIconSize(18, 18));
    button->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    button->setAutoRaise(true);
    button->setCursor(Qt::PointingHandCursor);
    button->setFocusPolicy(Qt::StrongFocus);
    connect(button, &QToolButton::clicked, this, run);
    m_held.watch(button);
    m_found->layout()->addWidget(button);
    button->installEventFilter(this); // as the cards (showCards)
    m_foundButtons.append(qMakePair(QPointer<QAbstractButton>(button), name));
    new PlaceWatcher(button, [this] { logPlaces(); });
    words << QStringLiteral("%1 (%2)").arg(name, where);
  };
  // The projects on this computer by name, then the cloud's folders and
  // projects (only what was fetched: no request for each key typed).
  for (const ProjectRow& project : std::as_const(m_projects)) {
    if (project.name.contains(search, Qt::CaseInsensitive) && !m_groups->inCloudGroup(project)) {
      const QString root = project.root;
      addFound(spaces::projectIcon(project, RowMarks()), project.name, tr("Projects"), [this, root] {
        start::Row row;
        row.kind = start::Row::Kind::Project;
        row.root = root;
        selectRow(row);
      });
    }
  }
  if (CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr; cloud != nullptr && cloud->available()) {
    for (const spaces::Item& item : cloud->search(search)) {
      QString where = cloud->pathText(item.id);
      where = where.section(QStringLiteral(" › "), 0, -2);
      const QString id = item.id;
      if (item.folder()) {
        addFound(QStringLiteral("cloud-folder"), item.name, where, [this, id] {
          const QSignalBlocker blocker(m_search);
          m_search->clear();
          m_groups->openFolder(id);
          rebuildList();
        });
      } else {
        const ProjectRow* copy = m_groups->workingCopy(id);
        addFound(copy != nullptr ? spaces::projectIcon(*copy, RowMarks()) : QStringLiteral("cloud"), item.name, where,
                 [this, id] { chooseCloud(id); });
      }
    }
  }
  if (!m_foundButtons.isEmpty()) {
    auto* heading = new QLabel(tr("Projects and folders"));
    heading->setFont(scaledFont(heading, 0.85, true));
    setRoleStyleSheet(heading, ColorRole::TextSecondary);
    static_cast<QVBoxLayout*>(m_found->layout())->insertWidget(0, heading);
    auto* designs = new QLabel(tr("Designs"));
    designs->setFont(scaledFont(designs, 0.85, true));
    setRoleStyleSheet(designs, ColorRole::TextSecondary);
    m_found->layout()->addWidget(designs);
  }
  m_found->setVisible(!m_foundButtons.isEmpty());
  const QString line = QStringLiteral("Start page search found: %1")
                           .arg(words.isEmpty() ? QStringLiteral("none") : words.join(QStringLiteral(" | ")));
  if (line != m_loggedFound) {
    m_loggedFound = line;
    qInfo().noquote() << line;
  }
}

void StartPage::chooseCloud(const QString& id) {
  // A working copy here: its designs as any project's.
  if (const ProjectRow* copy = m_groups->workingCopy(id)) {
    start::Row row;
    row.kind = start::Row::Kind::Project;
    row.root = copy->root;
    m_adding = false;
    selectRow(row);
    return;
  }
  start::Row row;
  row.kind = start::Row::Kind::Cloud;
  row.root = id;
  m_adding = false;
  selectRow(row);
}

void StartPage::openAddCard(const spaces::Group& group, const QString& parentId) {
  if (!m_search->text().isEmpty()) {
    const QSignalBlocker blocker(m_search);
    m_search->clear();
  }
  m_adding = true;
  m_addCard->showFor(group, parentId);
  rebuildList();
  revealAddCardSoon();
}

void StartPage::revealAddCardSoon() {
  if (m_addRevealQueued) {
    return;
  }
  m_addRevealQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_addRevealQueued = false;
    revealAddCard();
  });
}

void StartPage::revealAddCard() {
  if (!m_adding || isHidden() || m_addCard == nullptr || !m_addCard->isVisible()) {
    return;
  }
  // The card's rows laid out and the page's scroll range set for them.
  QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  // Its title first, then its buttons: where the page is lower than the
  // card, the buttons stay in sight.
  m_scroll->ensureWidgetVisible(m_addCard->titleWidget(), 0, kBodyMargin);
  m_scroll->ensureWidgetVisible(m_addCard->primaryButton(), 0, kBodyMargin);
}

void StartPage::closeAddCard() {
  if (!m_adding) {
    return;
  }
  // The column as it was before the card.
  m_adding = false;
  m_loggedList.clear();
  m_loggedPlace.clear();
  rebuildList();
}

bool StartPage::addCardAvailable(const QString& groupKey) const {
  const CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const QVector<spaces::Group> groups = cloud != nullptr ? cloud->groups() : spaces::groups(false, QString(), {});
  return std::any_of(groups.cbegin(), groups.cend(),
                     [&groupKey](const spaces::Group& group) { return group.key == groupKey; }) ||
         (groupKey != QLatin1String("projects") && cloud != nullptr && cloud->available() && !cloud->loaded());
}

bool StartPage::cardFormAvailable() const {
  const CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  return cloud != nullptr && cloud->available();
}

bool StartPage::showAddCard(const QString& groupKey) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const QVector<spaces::Group> groups = cloud != nullptr ? cloud->groups() : spaces::groups(false, QString(), {});
  for (const spaces::Group& group : groups) {
    if (group.key == groupKey) {
      openAddCard(group, group.rootId);
      return true;
    }
  }
  // A MitCad Cloud group not read yet (New Project's Storage MitCad Cloud
  // right after it was turned on, mitcad#2628): its card once the groups
  // are, as the move and publish forms wait.
  if (groupKey != QLatin1String("projects") && cloud != nullptr && cloud->available() && !cloud->loaded()) {
    return showCardForm(
        groupKey, QStringLiteral("new project"),
        [this](const spaces::Group& group) { m_addCard->showFor(group, group.rootId); },
        tr("Could not make the project: MitCad Cloud shows no group to make projects in."));
  }
  return false;
}

bool StartPage::showPublishCard(const QString& groupKey, const StartAddCard::Publish& publish) {
  return showCardForm(
      groupKey, QStringLiteral("publish"),
      [this, publish](const spaces::Group& group) { m_addCard->showPublish(group, publish); },
      tr("Could not publish the design: MitCad Cloud shows no group to make projects in."));
}

bool StartPage::showMoveCard(const QString& groupKey, const StartAddCard::Move& move) {
  return showCardForm(
      groupKey, QStringLiteral("move"), [this, move](const spaces::Group& group) { m_addCard->showMove(group, move); },
      tr("Could not move the project: MitCad Cloud shows no group to make projects in."));
}

void StartPage::aiStateChanged() {
  m_addCard->updateSuggest();
  m_projectCard->updateSuggest();
}

bool StartPage::publishFormOpen() const {
  return (m_adding && m_addCard->publishing()) || (!isHidden() && m_projectCard->publishOpen());
}

QJsonObject StartPage::fillPublishSuggestion(const QJsonObject& arguments, QString* error) {
  // The add card's publish form first, else the project card's Publish….
  if (m_adding && m_addCard->publishing()) {
    return m_addCard->fillSuggestion(arguments, error);
  }
  if (!isHidden() && m_projectCard->publishOpen()) {
    return m_projectCard->fillSuggestion(arguments, error);
  }
  *error = publish_suggest::noFormText();
  return {};
}

bool StartPage::showCardForm(const QString& groupKey, const QString& what,
                             std::function<void(const spaces::Group&)> form, const QString& failure) {
  watchSpaces();
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr || !cloud->available()) {
    return false;
  }
  m_pendingGroup = groupKey;
  m_pendingForm = std::move(form);
  m_pendingFailure = failure;
  if (showPendingForm()) {
    return true;
  }
  // Read now while the page shows; else its show reads them.
  qInfo().noquote() << QStringLiteral("Start page add card: %1 form waits for the MitCad Cloud groups").arg(what);
  if (!isHidden() && !cloud->loading()) {
    cloud->load();
  }
  return true;
}

bool StartPage::showPendingForm() {
  if (!m_pendingForm) {
    return true;
  }
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  if (cloud == nullptr || !cloud->available()) {
    m_pendingForm = nullptr;
    return true;
  }
  for (const spaces::Group& group : cloud->groups()) {
    // Its folders read first, for the card's Folder.
    if (group.key != m_pendingGroup || cloud->filling(group.rootId)) {
      continue;
    }
    const std::function<void(const spaces::Group&)> form = std::move(m_pendingForm);
    m_pendingForm = nullptr;
    if (!m_search->text().isEmpty()) {
      const QSignalBlocker blocker(m_search);
      m_search->clear();
    }
    m_adding = true;
    form(group);
    rebuildList();
    revealAddCardSoon();
    return true;
  }
  // Still being read, or read at the page's show.
  if (cloud->loading() || (!cloud->loaded() && cloud->loadError().isEmpty())) {
    return false;
  }
  // The groups could not be read, or the group is not there: said in the
  // page's notice.
  m_pendingForm = nullptr;
  const QString text = !cloud->loadError().isEmpty() ? cloud->loadError() : m_pendingFailure;
  qInfo().noquote() << QStringLiteral("Start page add card: form not shown: %1").arg(logname::text(text));
  showNotice(text, false, true);
  return true;
}

void StartPage::showNotice(const QString& text, bool undo, bool error) {
  if (text.isEmpty()) {
    m_notice->hide();
    return;
  }
  m_noticeText->setText(text);
  m_noticeUndo->setVisible(undo);
  // The failure's words in the error's text color, a change's in the
  // page's; the band's own fill (UI conventions, Messages and severity).
  QPalette palette = m_notice->palette();
  palette.setColor(QPalette::Window, roleColor(error ? ColorRole::ErrorFill : ColorRole::HoverFill, this));
  m_notice->setPalette(palette);
  setRoleStyleSheet(m_noticeText, error ? ColorRole::ErrorText : ColorRole::Text);
  m_notice->show();
  const QString line = QStringLiteral("Start page notice: %1%2").arg(text, undo ? QStringLiteral(" [Undo]") : QString());
  if (line != m_loggedNotice) {
    m_loggedNotice = line;
    qInfo().noquote() << line;
  }
  logPlaces();
}

void StartPage::viewOnWeb(const QString& id) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  // A project's page; a folder has none of its own: the account's.
  const QString next = item != nullptr && !item->folder() ? QStringLiteral("/p/%1").arg(id) : QString();
  choose(QStringLiteral("View on the Web"), [this, next] {
    if (m_host.openInCloud) {
      m_host.openInCloud(next);
    }
  });
}

void StartPage::downloadCopy(const QString& id) {
  CloudSpaces* cloud = m_host.spaces ? m_host.spaces() : nullptr;
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  if (item == nullptr) {
    return;
  }
  const QString name = item->name;
  const QString location = dialogDirectory(window(), tr("Download a Copy of %1").arg(name), projectsDirectory());
  if (location.isEmpty()) {
    return;
  }
  // A new folder named after the project in the folder chosen.
  QString dir = QDir(location).filePath(name);
  for (int n = 2; QFileInfo::exists(dir) && !QDir(dir).isEmpty() && n < 1000; ++n) {
    dir = QDir(location).filePath(QStringLiteral("%1 %2").arg(name).arg(n));
  }
  showNotice(tr("Downloading a copy of %1…").arg(name), false, false);
  cloud->downloadCopy(id, dir, [this, name](const QString& error, const QString& root) {
    if (!error.isEmpty()) {
      showNotice(error, false, true);
      return;
    }
    showNotice(tr("A copy of %1 is in %2, a local project.").arg(name, QDir::toNativeSeparators(root)), false, false);
    if (m_host.openProjectFolder) {
      m_host.openProjectFolder(root);
    }
    loadProjects();
  });
}

// ---------------------------------------------------------------------------
// The Community row (mitcad#2335)

void StartPage::buildCommunity(QVBoxLayout* rows, QVBoxLayout* right) {
  if (!m_host.community) {
    return;
  }
  // After the project groups (mitcad#2336).
  auto* row = new StartNavRow(QStringLiteral("community"), tr("Community"));
  row->setObjectName(QStringLiteral("startPageCommunityRow"));
  row->setToolTip(tr("Publications shared in the MitCad Cloud community"));
  row->setCheckable(true);
  m_communityRow = row;
  connect(m_communityRow, &QAbstractButton::clicked, this, [this] {
    start::Row chosen;
    chosen.kind = start::Row::Kind::Community;
    selectRow(chosen);
  });
  rows->insertWidget(rows->indexOf(m_groups) + 1, m_communityRow);
  m_communityRow->hide();
  StartCommunity::Host host;
  host.community = m_host.community;
  host.openUrl = m_host.openUrl;
  host.openPublication = m_host.openCommunity;
  host.placesChanged = [this] { logPlaces(); };
  m_community = new StartCommunity(m_scroll, std::move(host));
  m_community->hide();
  right->addWidget(m_community, 1);
  new PlaceWatcher(m_communityRow, [this] { logPlaces(); });
  // Turned on or off here, in Send Feedback or in Preferences; once the
  // event loop is back, so that the window's cloud follows first.
  connect(&CloudConsent::instance(), &CloudConsent::enabledChanged, this,
          [this] { TestSync::singleShot(0, this, [this] { fillCommunity(); }); });
  fillCommunity();
}

void StartPage::fillCommunity() {
  if (m_communityRow == nullptr) {
    return;
  }
  const bool shown = start::communityShown(cloudEnabled(), m_host.community() != nullptr);
  m_communityRow->setVisible(shown);
  // The row is the MitCad Cloud section's last (mitcad#2978).
  m_groups->setCloudHeading(shown);
  if (!shown) {
    // Off: nothing kept of what it read, nothing sent.
    m_community->reset();
  }
  // Community while it is not there: Recent.
  const start::Row row = start::shownRow(m_row, shown);
  if (row != m_row) {
    m_row = row;
    start::saveRow(row);
    m_loggedList.clear();
    if (!m_search->text().isEmpty()) {
      // The community's search ends with it.
      const QSignalBlocker blocker(m_search);
      m_search->clear();
    }
    if (isVisible()) {
      rebuildList(); // else when the page shows
    }
  }
  if (!isHidden()) {
    const QString line = shown ? QStringLiteral("shown") : QStringLiteral("hidden");
    if (line != m_loggedCommunity) {
      m_loggedCommunity = line;
      qInfo().noquote() << QStringLiteral("Start page community row: %1").arg(line);
    }
  }
  logPlaces();
}

bool StartPage::communityAvailable() const { return m_communityRow != nullptr && !m_communityRow->isHidden(); }

bool StartPage::browseCommunity(const QString& from) {
  if (!communityAvailable()) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Start page community: browse from %1").arg(from);
  // The gallery, not a publication's details left open.
  m_community->showGallery();
  start::Row chosen;
  chosen.kind = start::Row::Kind::Community;
  selectRow(chosen);
  return true;
}

bool StartPage::showCommunity() {
  if (m_community == nullptr) {
    return false;
  }
  const bool community = m_row.kind == start::Row::Kind::Community;
  m_search->setPlaceholderText(community ? tr("Search the community") : tr("Search designs, projects and folders"));
  m_search->setAccessibleName(m_search->placeholderText());
  m_search->setToolTip(community ? tr("Finds the publications whose title, tags, category or description hold the text")
                                 : tr("Finds the designs, projects and cloud folders whose name holds the text"));
  if (!community) {
    m_community->hide();
    m_listScroll->show();
    return false;
  }
  // The community's own view in the right column, the search box searching
  // it (after a pause in the typing).
  m_title->hide();
  rebuildPlace(nullptr, {});
  showCards({});
  m_listScroll->hide();
  m_community->show();
  m_loggedPlace.clear();
  m_loggedSearch.clear();
  const bool chosenNow = m_loggedList.isEmpty();
  m_loggedList = QStringLiteral("community");
  m_community->setSearch(m_search->text());
  m_community->showView(chosenNow);
  logPlaces();
  return true;
}

void StartPage::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_placesQueued) {
    return;
  }
  m_placesQueued = true;
  TestSync::singleShot(0, this, [this] {
    m_placesQueued = false;
    if (!isVisible()) {
      return;
    }
    logScroll();
    QStringList lines;
    const auto add = [&lines](const QString& name, const QWidget* widget) {
      QPoint at;
      if (placeOf(widget, &at)) {
        lines << QStringLiteral("Start page %1 at %2,%3").arg(name).arg(at.x()).arg(at.y());
      }
    };
    for (auto* tile : findChildren<QAbstractButton*>()) {
      const QString name = tile->objectName();
      if (name.startsWith(QLatin1String("startPageAction_"))) {
        add(QStringLiteral("action ") + plain(tile->text()), tile);
      } else if (name.startsWith(QLatin1String("startPageResource_"))) {
        add(QStringLiteral("resource ") + plain(tile->text()), tile);
      }
    }
    add(QStringLiteral("filter Recent"), m_recentRow);
    add(QStringLiteral("filter Pinned"), m_pinnedRow);
    // The groups' headers, rows and add rows (mitcad#2336).
    m_groups->addPlaces(&lines);
    add(QStringLiteral("community row"), m_communityRow);
    add(QStringLiteral("search"), m_search);
    add(QStringLiteral("notice undo"), m_noticeUndo);
    add(QStringLiteral("notice close"), m_noticeClose);
    add(QStringLiteral("cloud only open"), m_cloudOnlyOpen);
    for (const auto& found : std::as_const(m_foundButtons)) {
      add(QStringLiteral("found ") + found.second, found.first);
    }
    if (m_projectCard != nullptr) {
      m_projectCard->addPlaces(&lines);
    }
    if (m_addCard != nullptr) {
      m_addCard->addPlaces(&lines);
    }
    for (const auto& crumb : std::as_const(m_crumbButtons)) {
      add(QStringLiteral("crumb ") + logname::file(crumb.second), crumb.first);
    }
    for (const auto& folder : std::as_const(m_folderButtons)) {
      add(QStringLiteral("folder ") + logname::file(folder.second), folder.first);
    }
    add(QStringLiteral("view Cards"), m_cardsView);
    add(QStringLiteral("view List"), m_listView);
    add(QStringLiteral("browse Tree"), m_treeView);
    add(QStringLiteral("browse Cards"), m_folderView);
    add(QStringLiteral("new folder"), m_placeNewFolder);
    // The tree's rows in sight.
    if (m_tree->isVisible()) {
      const QRect sight = m_tree->viewport()->rect();
      for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
        const QRect rect = m_tree->visualItemRect(*it);
        if (rect.isValid() && sight.contains(rect.center()) &&
            !m_tree->viewport()->visibleRegion().intersected(rect).isEmpty()) {
          // The name's middle, left in the row: a click there hits the name.
          const QPoint point(std::min(rect.left() + 30, rect.center().x()), rect.center().y());
          const QPoint at = m_tree->viewport()->mapTo(m_tree->window(), point);
          lines << QStringLiteral("Start page tree folder %1 at %2,%3")
                       .arg(logname::file((*it)->data(0, kTreeKeyRole).toString()))
                       .arg(at.x())
                       .arg(at.y());
        }
      }
    }
    for (const QPointer<QWidget>& widget : std::as_const(m_cardWidgets)) {
      const auto* card = static_cast<const RecentCard*>(widget.data());
      if (card == nullptr) {
        continue;
      }
      const QString key = logname::file(card->design().key);
      if (card->otherFile()) {
        add(QStringLiteral("file ") + key, card);
        continue;
      }
      add(QStringLiteral("card ") + key, card);
      // The star's centre, while the card is in sight.
      QPoint at;
      if (placeOf(card, &at)) {
        const QPoint star = card->mapTo(card->window(), card->starRect().center());
        lines << QStringLiteral("Start page star %1 at %2,%3").arg(key).arg(star.x()).arg(star.y());
      }
      if (card->removeButton() != nullptr) {
        add(QStringLiteral("remove ") + key, card->removeButton());
      }
      if (card->tagsField() != nullptr) {
        add(QStringLiteral("card tags field ") + key, card->tagsField());
      }
    }
    if (m_community != nullptr) {
      m_community->addPlaces(&lines);
    }
    add(QStringLiteral("drop area"), m_dropArea);
    add(QStringLiteral("cloud card"), m_cloudCard);
    add(QStringLiteral("cloud turn on"), m_cloudTurnOn);
    add(QStringLiteral("cloud terms"), m_cloudTerms);
    add(QStringLiteral("cloud sign in"), m_cloudSignIn);
    add(QStringLiteral("cloud browse community"), m_cloudBrowse);
    add(QStringLiteral("cloud reports"), m_cloudOpen);
    add(QStringLiteral("cloud header"), m_cloudHeader);
    add(QStringLiteral("cloud usage"), m_cloudUsage);
    if (m_activity != nullptr) {
      m_activity->addPlaces(&lines);
    }
    add(QStringLiteral("link What's New"), m_whatsNew);
    // A free place among a project's designs, where the folder shown has its
    // menu (contextMenuEvent, mitcad#7207): the lowest at the list's right end.
    if (m_row.kind == start::Row::Kind::Project && m_placeRow->isVisible() && m_listScroll->isVisible()) {
      const QWidget* list = m_listScroll->viewport();
      for (int y = list->height() - 8; y > 0; y -= 24) {
        const QPoint point(list->width() - 8, y);
        const QWidget* there = list->childAt(point);
        if (list->visibleRegion().contains(point) &&
            (there == nullptr || there == m_listSide || there == m_folders || there == m_cards)) {
          const QPoint at = list->mapTo(list->window(), point);
          lines << QStringLiteral("Start page list free place at %1,%2").arg(at.x()).arg(at.y());
          break;
        }
      }
    }
    // The page's own background, where no control is (mitcad#2991): in the
    // backdrop's padding left of the content, halfway down.
    {
      const QPoint point(m_column->contentsMargins().left() - kBackdropPadding / 2, height() / 2);
      if (rect().contains(point) && childAt(point) == nullptr) {
        const QPoint at = mapTo(window(), point);
        lines << QStringLiteral("Start page background at %1,%2").arg(at.x()).arg(at.y());
      }
    }
    if (lines == m_loggedPlaces) {
      return;
    }
    m_loggedPlaces = lines;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  });
}

bool StartPage::eventFilter(QObject* watched, QEvent* event) {
  if (m_cloudHeader != nullptr && watched == m_cloudHeader && event->type() == QEvent::MouseButtonRelease &&
      static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton && cloudEnabled()) {
    choose(QStringLiteral("MitCad Cloud on the web"), [this] {
      if (m_host.openInCloud) {
        m_host.openInCloud(QString());
      }
    });
    return true;
  }
  // A design's card dragged onto a folder (mitcad#7379).
  if (watched->isWidgetType() && watched->objectName() == QLatin1String("startPageCard") &&
      cardDragEvent(static_cast<QWidget*>(watched), event)) {
    return true;
  }
  // A folder of the tree likewise (mitcad#7844): the mouse's events are the
  // viewport's, the keys the tree's own.
  if (m_tree != nullptr && (watched == m_tree || watched == m_tree->viewport()) &&
      cardDragEvent(static_cast<QWidget*>(watched), event)) {
    return true;
  }
  // The open add card's buttons moved (a row shown above them): in sight
  // again.
  if (m_adding && m_addCard != nullptr && watched == m_addCard->primaryButton() && event->type() == QEvent::Move) {
    revealAddCardSoon();
  }
  if (m_placeSplit != nullptr && (watched == m_tree || watched == m_listScroll) &&
      (event->type() == QEvent::ShowToParent || event->type() == QEvent::HideToParent)) {
    m_placeSplit->setVisible(m_tree->isVisibleTo(m_placeSplit) || m_listScroll->isVisibleTo(m_placeSplit));
  }
  // A press in the search field gives it the keyboard, whatever delivered
  // the press: the letters typed then are the field's, never the window's
  // single-key shortcuts (S, Command Search). Qt gives the focus on a click
  // only for the system's own mouse events.
  if (watched == m_search && event->type() == QEvent::MouseButtonPress && !m_search->hasFocus()) {
    m_search->setFocus(Qt::MouseFocusReason);
  }
  // The same for the tree: a press on a row gives it the arrow keys. The
  // search field's filter is installed before the tree is made, and its
  // events (its parent set by the layouts) come here already then.
  if (m_tree != nullptr && watched == m_tree->viewport() && event->type() == QEvent::MouseButtonPress && !m_tree->hasFocus()) {
    m_tree->setFocus(Qt::MouseFocusReason);
  }
  // The right side's width sets its grids' columns.
  if (m_listScroll != nullptr && watched == m_listScroll->viewport() && event->type() == QEvent::Resize) {
    layoutGrids();
  }
  // The keyboard on a card, a folder's or a found project's button (Enter
  // from the tree, Tab, the arrow keys): the list scrolled to it
  // (mitcad#6967). Not for a press, which would move the card from under
  // the pointer before its release, nor for a window or a menu that gives
  // the focus back.
  if (m_listScroll != nullptr && event->type() == QEvent::FocusIn && watched->isWidgetType() &&
      m_listSide->isAncestorOf(static_cast<QWidget*>(watched))) {
    const Qt::FocusReason reason = static_cast<QFocusEvent*>(event)->reason();
    if (reason != Qt::MouseFocusReason && reason != Qt::ActiveWindowFocusReason && reason != Qt::PopupFocusReason) {
      revealInList(static_cast<QWidget*>(watched));
    }
  }
  // The page's height, or the content's, changed: the cloud card's rows and
  // the Resources' lines shown only where they fit (fitSide).
  if (m_resources != nullptr && event->type() == QEvent::Resize &&
      (watched == m_scroll->viewport() || watched == m_scroll->widget())) {
    fitSideSoon();
  }
  if (!isHidden() && watched->isWidgetType() && m_bars.contains(static_cast<QWidget*>(watched))) {
    switch (event->type()) {
    case QEvent::Show:
    case QEvent::Hide:
    case QEvent::Move:
    case QEvent::Resize:
      placeSoon();
      break;
    default:
      break;
    }
  }
  // Also before the window shows (the Start tab at launch): the docks the
  // Docked layout hides make the view wider then, and the page must follow
  // it or it keeps the view's earlier, narrower size.
  if (watched == m_viewer && event->type() == QEvent::Resize && !isHidden()) {
    place();
  }
  // Another of the view's children came above the page: back under it at
  // once. Qt sends the event when that raise is done and paints nothing in
  // between; from a queued call the page came back only after the frames
  // painted before it, and a window resized by dragging showed the cube's
  // buttons over the page (mitcad#6376). Also before the window shows (the
  // Start tab at launch), for its first frame. The page's own raise sends
  // no event here: it does not watch itself.
  if (watched != m_viewer && event->type() == QEvent::ZOrderChange && !isHidden()) {
    raise();
  }
  return QWidget::eventFilter(watched, event);
}

// What the page's controls leave ends at the page (mitcad#2991): Qt hands
// an ignored mouse, menu or wheel event on to the parent, the 3D view, which
// opened its own menu on a right click's release (before or instead of a
// card's), picked or zoomed behind the page.
void StartPage::mousePressEvent(QMouseEvent* event) { event->accept(); }
void StartPage::mouseReleaseEvent(QMouseEvent* event) { event->accept(); }
void StartPage::mouseDoubleClickEvent(QMouseEvent* event) { event->accept(); }
void StartPage::contextMenuEvent(QContextMenuEvent* event) {
  event->accept();
  // The empty place beside and under a project's folder buttons and cards:
  // New Folder… in the folder shown (mitcad#5961).
  if (m_row.kind == start::Row::Kind::Project && m_search->text().trimmed().isEmpty() && m_placeRow->isVisible() &&
      m_listScroll->isVisible() && m_listScroll->rect().contains(m_listScroll->mapFromGlobal(event->globalPos()))) {
    showFolderMenu(m_row.root, m_row.folder, event->globalPos());
  }
}
void StartPage::wheelEvent(QWheelEvent* event) { event->accept(); }

void StartPage::paintEvent(QPaintEvent*) {
  // A rounded surface with every card's radius on all four corners
  // (kCardRadius, mitcad#1990) inset from the view's edges (mitcad#1439), the view's
  // background around it: the page paints all of itself, so nothing the GL
  // view under it drew last shows at its corners, in either layout.
  QPainter painter(this);
  start::Backdrop backdrop;
  // The cards' surface (cardFillColor's, opaque): the panels and the
  // content are painted on it (mitcad#1990).
  backdrop.fill = palette().color(QPalette::Window);
  backdrop.border = roleColor(ColorRole::Line, this);
  m_viewer->backgroundColors(backdrop.viewTop, backdrop.viewBottom);
  backdrop.radius = start::kBackdropRadius;
  start::paintBackdrop(painter, size(),
                       start::backdropRect(size(), kBackdropInset, m_backdropTop, m_backdropBelow, kBackdropGap),
                       backdrop);
}

void StartPage::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::ApplicationPaletteChange) {
    // The icons are drawn for the palette when they are painted.
    for (QWidget* child : findChildren<QWidget*>()) {
      child->update();
    }
    // The links' accent in the cloud card's text.
    fillCloud();
  }
}

QStringList StartPage::droppedPaths(const QMimeData* mime) const {
  QStringList paths;
  if (mime == nullptr) {
    return paths;
  }
  for (const QUrl& url : mime->urls()) {
    if (url.isLocalFile() && (!m_host.canOpen || m_host.canOpen(url.toLocalFile()))) {
      paths << url.toLocalFile();
    }
  }
  return paths;
}

void StartPage::setDropActive(bool active) { static_cast<StartDropArea*>(m_dropArea)->setActive(active); }

void StartPage::dragEnterEvent(QDragEnterEvent* event) {
  if (!droppedPaths(event->mimeData()).isEmpty()) {
    event->acceptProposedAction();
    setDropActive(true);
  }
}

void StartPage::dragMoveEvent(QDragMoveEvent* event) {
  if (!droppedPaths(event->mimeData()).isEmpty()) {
    event->acceptProposedAction();
  }
}

void StartPage::dragLeaveEvent(QDragLeaveEvent* event) {
  setDropActive(false);
  QWidget::dragLeaveEvent(event);
}

void StartPage::dropEvent(QDropEvent* event) {
  setDropActive(false);
  const QStringList paths = droppedPaths(event->mimeData());
  if (paths.isEmpty()) {
    return;
  }
  event->acceptProposedAction();
  QStringList names;
  for (const QString& path : paths) {
    names << QFileInfo(path).fileName();
  }
  qInfo().noquote() << QStringLiteral("Start page dropped: %1").arg(logname::file(names).join(QStringLiteral(", ")));
  // Later, so that the drag ends first.
  QTimer::singleShot(0, this, [this, paths] { m_host.drop(paths); });
}

} // namespace mitcad
