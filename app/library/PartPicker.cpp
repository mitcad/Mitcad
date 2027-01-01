// SPDX-License-Identifier: MIT
#include "PartPicker.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QByteArray>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFontMetrics>
#include <QFrame>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHelpEvent>
#include <QItemSelectionModel>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QListView>
#include <QMainWindow>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QScreen>
#include <QScrollBar>
#include <QSettings>
#include <QShortcut>
#include <QSignalBlocker>
#include <QSlider>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QToolButton>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../build/BuildCatalog.hpp"
#include "../cloud/CloudLibraryData.hpp"
#include "../files/Libraries.hpp"
#include "../files/LibraryAutoUpdate.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/BackgroundCheck.hpp"
#include "../framework/DesignWindows.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Json.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/WindowStyle.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "JunctionParts.hpp"
#include "MountFrames.hpp"
#include "OptionChooser.hpp"
#include "PartFavourites.hpp"
#include "PartFilters.hpp"
#include "PartOptions.hpp"
#include "PartGridLook.hpp"
#include "PartSearch.hpp"
#include "PartStar.hpp"
#include "TilePictures.hpp"
#include "TypingPause.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

constexpr int kMinTile = 48;
constexpr int kMaxTile = 192;
constexpr int kDefaultTile = kDefaultTileSize;
constexpr int kHoverImage = 256;
// How many pictures one reading takes: a few, so that those of a group just
// opened wait little for the group left (mitcad#7269).
constexpr qsizetype kPicturesAtOnce = 8;

const QString kTileSizeKey = QStringLiteral("partPicker/tileSize");
const QString kGeometryKey = QStringLiteral("partPicker/geometry");
// The groups the user folded (mitcad#527), by key: a JSON array, as the
// stars (PartFavourites.cpp). Every picker's tree reads it when it is made.
const QString kFoldedKey = QStringLiteral("partPicker/foldedGroups");

QSet<QString> foldedGroups() {
  QSet<QString> folded;
  for (const QJsonValue& value : QJsonDocument::fromJson(QSettings().value(kFoldedKey).toByteArray()).array()) {
    if (!value.toString().isEmpty()) {
      folded.insert(value.toString());
    }
  }
  return folded;
}

void setGroupFolded(const QString& key, bool folded) {
  QSet<QString> all = foldedGroups();
  if (all.contains(key) == folded) {
    return;
  }
  if (folded) {
    all.insert(key);
  } else {
    all.remove(key);
  }
  QStringList keys(all.begin(), all.end());
  keys.sort();
  QSettings().setValue(kFoldedKey, QJsonDocument(QJsonArray::fromStringList(keys)).toJson(QJsonDocument::Compact));
}

// "<library>|<component>": how the design's parts know a part (a star
// knows a tile's row too, starredTile).
QString partId(const PickerPart& part) { return part.library + QLatin1Char('|') + part.component; }

QString partLabel(const PickerPart& part) { return part.library + QLatin1Char('/') + part.component; }

// Whether the tile is starred: a tile of a configuration row by its row
// (mitcad#491).
bool starredTile(const PickerPart& part) {
  return PartFavourites::instance().starred(part.library, part.component, part.config, part.defaultRow);
}

// The label with its row, as the tiles are logged: each row is a tile of
// its own (mitcad#484).
QString tileLabel(const PickerPart& part) {
  return part.config.isEmpty() ? partLabel(part) : QStringLiteral("%1 (%2)").arg(partLabel(part), part.config);
}

// The pictures read, by part and version, for every grid of the session; a
// row with a picture of its own (mitcad#484) by its row too; a kept picture
// file by its generation too (written again, mitcad#4684).
QString imageKey(const PickerPart& part) {
  const QString row = part.rowPreview ? part.config : QString();
  const QString generation = QString::number(part.previewGeneration);
  return QStringList{part.library, part.component, part.rev, part.url, row, part.previewFile, generation}.join(
      QLatin1Char('|'));
}

QHash<QString, QImage>& imageCache() {
  static QHash<QString, QImage> cache;
  return cache;
}

bool hasImage(const PickerPart& part) { return part.preview && !part.component.isEmpty(); }

// The picture fields of a listed part from another of the same key
// (mitcad#6793); false when they are the same already.
bool takePicture(PickerPart& listed, const PickerPart& from) {
  if (listed.preview == from.preview && listed.previewFile == from.previewFile &&
      listed.previewGeneration == from.previewGeneration) {
    return false;
  }
  listed.preview = from.preview;
  listed.previewFile = from.previewFile;
  listed.previewGeneration = from.previewGeneration;
  return true;
}

// A look run's hold on pictures (mitcad#5850): the components named in
// MITCAD_TEST_HOLD_PICTURES (ids, comma-separated) never have their
// pictures read, so that their tiles keep the loading square for a
// picture of it (tools/ui-gridfinity-review-look.sh). Said once per part.
bool heldPicture(const PickerPart& part) {
  static const QStringList held =
      qEnvironmentVariable("MITCAD_TEST_HOLD_PICTURES").split(QLatin1Char(','), Qt::SkipEmptyParts);
  if (held.isEmpty() || !hasImage(part) || !held.contains(part.component)) {
    return false;
  }
  static QSet<QString> said;
  if (!said.contains(imageKey(part))) {
    said.insert(imageKey(part));
    qInfo().noquote() << QStringLiteral("Part picker picture of %1 held: its tile stays loading").arg(partLabel(part));
  }
  return true;
}

// What the grid's reading needs of a part's picture (TilePictures.hpp).
TilePicture wantedPicture(const PickerPart& part) {
  TilePicture wanted;
  wanted.key = imageKey(part);
  // A row's own picture with its row (mitcad#484).
  wanted.label = part.rowPreview ? tileLabel(part) : partLabel(part);
  wanted.file = part.previewFile;
  wanted.library = part.library;
  wanted.url = part.url;
  wanted.rev = part.rev;
  wanted.component = part.component;
  wanted.config = part.rowPreview ? part.config : QString();
  return wanted;
}

void keepPicture(const TilePictureRead& read) {
  if (read.fromFile) {
    qInfo().noquote() << read.line;
  } else {
    qDebug().noquote() << read.line;
  }
  imageCache().insert(read.key, read.image);
}

// The part's picture, read now when it is not read yet (the native grid's
// hover card); null when it has none.
QImage readImage(const PickerPart& part) {
  const QString key = imageKey(part);
  if (!imageCache().contains(key)) {
    if (!hasImage(part) || heldPicture(part)) {
      // Not read and not kept: the tile asks no more (kImageRole).
      return {};
    }
    for (const TilePictureRead& read : readTilePictures({wantedPicture(part)}, libraryCommand)) {
      keepPicture(read);
    }
  }
  return imageCache().value(key);
}

// What the hover tells of a tile's part: its name, sizes and system,
// supplier, part number, library, licence, its uses in the design and why
// it does not fit. Rich text for the Qt hover; plain lines for the native
// grid's tooltip and hover card (mitcad#813).
QString partDetails(const PickerPart& shown, int uses, bool rich) {
  const auto line = [rich](const QString& label, const QString& value) {
    if (value.isEmpty()) {
      return QString();
    }
    return rich ? QStringLiteral("<br><b>%1</b> %2").arg(label, value.toHtmlEscaped())
                : QStringLiteral("\n%1 %2").arg(label, value);
  };
  QString text = rich ? QStringLiteral("<b>%1</b>").arg(shown.name.toHtmlEscaped()) : shown.name;
  QStringList about;
  for (const QString& one : {shown.sizes, shown.system}) {
    if (!one.isEmpty() && !about.contains(one)) {
      about << one;
    }
  }
  if (!about.isEmpty()) {
    const QString joined = about.join(QStringLiteral(", "));
    text += rich ? QStringLiteral("<br>") + joined.toHtmlEscaped() : QStringLiteral("\n") + joined;
  }
  text += line(PartGrid::tr("Supplier:"), shown.supplier);
  text += line(PartGrid::tr("Part number:"), shown.partNumber);
  // The suppliers of its rows (mitcad#949).
  QList<PartSupplier> others;
  for (const PartSupplier& one : shown.suppliers) {
    if (one.id != shown.supplier) {
      others.append(one);
    }
  }
  text += line(PartGrid::tr("Sold by:"), supplierNames(others));
  const QString library = shown.libraryName.isEmpty() || shown.libraryName == shown.library
                              ? shown.library
                              : QStringLiteral("%1 (%2)").arg(shown.libraryName, shown.library);
  text += line(PartGrid::tr("Library:"), QStringList{library, shown.version}.join(QLatin1Char(' ')).trimmed());
  text += line(PartGrid::tr("License:"), shown.license.isEmpty() ? PartGrid::tr("none") : shown.license);
  // Its library does not allow printing it as a service (mitcad#2214).
  if (shown.nonPrintable) {
    const QString noPrint = PartGrid::tr("Not for print services");
    text += rich ? QStringLiteral("<br><b>%1</b>").arg(noPrint.toHtmlEscaped()) : QStringLiteral("\n") + noPrint;
  }
  if (uses > 0) {
    text += line(PartGrid::tr("In this design:"), QString(QChar(0x00D7)) + QString::number(uses));
  }
  if (!shown.refused.isEmpty()) {
    const QString refused = shown.refusedVersion ? shown.refused : PartGrid::tr("Does not fit: %1").arg(shown.refused);
    text += rich ? QStringLiteral("<br><i>%1</i>").arg(refused.toHtmlEscaped()) : QStringLiteral("\n") + refused;
  }
  return text;
}

QIcon starIcon(bool on, const QColor& outline) {
  QPixmap pixmap(16, 16);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  paintPartStar(&painter, QRectF(0.0, 0.0, 16.0, 16.0), on, outline);
  painter.end();
  return QIcon(pixmap);
}

QIcon blankIcon() {
  QPixmap pixmap(16, 16);
  pixmap.fill(Qt::transparent);
  return QIcon(pixmap);
}

// A group's row: its count under the search and the filters, and whether
// it has none, so that it is greyed (mitcad#1015).
constexpr int kGroupCountRole = Qt::UserRole + 72;
constexpr int kEmptyGroupRole = Qt::UserRole + 73;

// The row of a group with no part under the search and the filters (the
// chosen one kept, mitcad#1015) greyed, also while it is the current one.
void greyEmptyGroup(QStyleOptionViewItem* option, const QModelIndex& index) {
  if (!index.data(kEmptyGroupRole).toBool()) {
    return;
  }
  // Selected too: the row is painted as unselected on the accent's band
  // (TableCellDelegate, PanelRowDelegate), in the greyed text colour.
  QPalette& colours = option->palette;
  colours.setColor(QPalette::Text, colours.color(QPalette::PlaceholderText));
  colours.setColor(QPalette::HighlightedText, colours.color(QPalette::PlaceholderText));
}

#ifdef MITCAD_MAC_UI
constexpr int kGroupStarRole = Qt::UserRole + 71;

// Keep the star's hit area in place without filling the whole sidebar
// with unchecked stars. The source-list row delegate retains its band.
class GroupDelegate final : public PanelRowDelegate {
public:
  using PanelRowDelegate::PanelRowDelegate;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    const QVariant starred = index.data(kGroupStarRole);
    if (starred.isValid()) {
      option->icon = starred.toBool() || option->state.testFlag(QStyle::State_MouseOver)
                         ? starIcon(starred.toBool(), option->palette.color(QPalette::PlaceholderText))
                         : blankIcon();
    }
    greyEmptyGroup(option, index);
  }
};
#else
// The groups' rows: an empty one greyed (mitcad#1015); painted as unselected
// and without the style's focus frame on GroupListTree's band (mitcad#5611).
class GroupDelegate final : public TableCellDelegate<QStyledItemDelegate> {
public:
  using TableCellDelegate<QStyledItemDelegate>::TableCellDelegate;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    greyEmptyGroup(option, index);
  }
};
#endif

// A tile: the picture at the top, the name and the sizes under it
// (tileBox, tileImageRect, PartGridLook).
class TileDelegate : public QStyledItemDelegate {
public:
  // `current`: the grid's chosen item's key, shown selected also when a
  // refill of the model has taken the view's selection.
  TileDelegate(const int* tile, const QString* current, QObject* parent)
      : QStyledItemDelegate(parent), m_tile(tile), m_current(current) {}

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex&) const override {
    return tileBox(*m_tile, option.fontMetrics);
  }

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem panel = option;
    initStyleOption(&panel, index);
    panel.text.clear();
    panel.icon = QIcon();
    const QWidget* widget = option.widget;
    QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    // The grid's chosen item shows selected also after a refill took the
    // view's selection.
    const bool selected =
        option.state.testFlag(QStyle::State_Selected) ||
        (m_current != nullptr && !m_current->isEmpty() && index.data(PartGridModel::kKeyRole).toString() == *m_current);
#ifndef MITCAD_MAC_UI
    // Selected: the accent's inset band (mitcad#2727), the style drawing
    // only its hover; the texts in their usual colours on it.
    panel.state &= ~(QStyle::State_Selected | QStyle::State_HasFocus);
    style->drawPrimitive(QStyle::PE_PanelItemViewItem, &panel, painter, widget);
    if (selected) {
      paintTileSelection(painter, option.rect, option.state.testFlag(QStyle::State_Active));
    }
#else
    Q_UNUSED(style);
#endif

    const int size = *m_tile;
    const QRect tile = option.rect;
    const QRect image = tileImageRect(tile, size);
    const QPalette& palette = option.palette;
#ifdef MITCAD_MAC_UI
    const QColor text = palette.color(selected ? QPalette::HighlightedText : QPalette::Text);
#else
    const QColor text = tileNameColour(palette);
#endif
    const QColor faint = tileSizesColour(palette);
    painter->save();
    if (!index.data(PartGridModel::kRefusedRole).toString().isEmpty()) {
      painter->setOpacity(0.38);
    }
#ifdef MITCAD_MAC_UI
    if (selected) {
      QColor fill = palette.color(QPalette::Highlight);
      fill.setAlpha(38);
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(QPen(palette.color(QPalette::Highlight), 1));
      painter->setBrush(fill);
      painter->drawRoundedRect(QRectF(image).adjusted(-4, -4, 4, 4), 8, 8);
    }
#endif
    const QPixmap picture = index.data(PartGridModel::kImageRole).value<QPixmap>();
    if (picture.isNull()) {
      // No picture: the component icon, muted (mitcad#5613); one being read:
      // the faint square.
      if (index.data(PartGridModel::kNoImageRole).toBool()) {
        paintNoPicture(painter, image);
      } else {
        paintLoadingPicture(painter, image);
      }
    } else {
      const QSize shown = picture.size() / picture.devicePixelRatio();
      painter->drawPixmap(image.left() + (size - shown.width()) / 2, image.top() + (size - shown.height()) / 2, picture);
    }
    const QFontMetrics metrics = option.fontMetrics;
    const int line = metrics.height();
    // The name whole in up to two lines (mitcad#5613), the sizes right
    // under its last line.
    const int textWidth = std::min(tile.width() - 6, tileTextWidth(size, option.fontMetrics));
    const QRect firstLine(tile.left() + (tile.width() - textWidth) / 2, image.bottom() + 5, textWidth, line);
    const QStringList nameLines = tileNameLines(index.data(Qt::DisplayRole).toString(), option.font, textWidth);
    const int nameLineCount = std::max(1, static_cast<int>(nameLines.size()));
    const QRect nameRect(firstLine.left(), firstLine.top(), textWidth, line * nameLineCount);
#ifdef MITCAD_MAC_UI
    if (selected) {
      int widest = 0;
      for (const QString& nameLine : nameLines) {
        widest = std::max(widest, metrics.horizontalAdvance(nameLine));
      }
      const int captionWidth = std::min(nameRect.width(), widest + 12);
      const QRect caption(nameRect.center().x() - captionWidth / 2, nameRect.top(), captionWidth, nameRect.height());
      painter->setPen(Qt::NoPen);
      painter->setBrush(palette.brush(QPalette::Highlight));
      painter->drawRoundedRect(QRectF(caption), 4, 4);
    }
#endif
    painter->setFont(option.font);
    painter->setPen(text);
    for (int row = 0; row < nameLines.size(); ++row) {
      painter->drawText(firstLine.translated(0, row * line), Qt::AlignHCenter | Qt::AlignVCenter, nameLines.at(row));
    }
    const QString sizes = index.data(PartGridModel::kSizesRole).toString();
    if (!sizes.isEmpty()) {
      QFont smaller = option.font;
      if (smaller.pointSizeF() > 0.0) {
        smaller.setPointSizeF(smaller.pointSizeF() * 0.9);
      }
      const QFontMetrics smallMetrics(smaller);
      const QRect sizesRect(tile.left() + 3, nameRect.bottom() + 1, tile.width() - 6, line);
      painter->setFont(smaller);
      painter->setPen(faint);
      painter->drawText(sizesRect, Qt::AlignHCenter | Qt::AlignVCenter,
                        smallMetrics.elidedText(sizes, Qt::ElideRight, sizesRect.width()));
    }
    // A library for subscribers (mitcad#6093): its badge in the picture's
    // upper left corner, the count under it.
    const QString level = index.data(PartGridModel::kLevelRole).toString();
    int countTop = image.top();
    if (!level.isEmpty()) {
      const QRect badge = tileLevelRect(tile, size, level, option.font);
      paintLevelBadge(painter, badge, level, option.font, palette);
      countTop = badge.bottom() + 3;
    }
    // How many times the design uses it (In this design).
    const int count = index.data(PartGridModel::kCountRole).toInt();
    if (count > 0) {
      const QString times = QString(QChar(0x00D7)) + QString::number(count);
      painter->setFont(option.font);
      const QRect badge(image.left(), countTop, metrics.horizontalAdvance(times) + 8, line + 2);
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(Qt::NoPen);
      // The accent under AccentText (mitcad#2727), whatever the palette's
      // highlight is.
      painter->setBrush(tileBadgeFill(palette));
      painter->drawRoundedRect(QRectF(badge), 4.0, 4.0);
      painter->setPen(tileBadgeText(palette));
      painter->drawText(badge, Qt::AlignCenter, times);
    }
    const QVariant starred = index.data(PartGridModel::kStarRole);
    if (starred.isValid()) {
      // Over the picture: on a disc of its own whether the tile is
      // selected or not (mitcad#1014).
      paintTileStar(painter, QRectF(tileStarRect(tile, size)), starred.toBool(), palette);
    }
    painter->restore();
  }

private:
  const int* m_tile;
  const QString* m_current;
};

} // namespace

// ---------------------------------------------------------------------------
// Parts from the library commands

PickerPart pickerPart(const QJsonObject& component) {
  PickerPart part;
  part.library = str(component, "library");
  part.libraryName = str(component, "library_name");
  part.url = str(component, "url");
  part.rev = str(component, "rev");
  part.version = str(component, "version");
  part.component = str(component, "id");
  if (part.component.isEmpty()) {
    part.component = str(component, "component");
  }
  part.name = str(component, "name");
  part.category = str(component, "category");
  // Its categories and their groups (mitcad#527): {category, path, order}.
  for (const QJsonValue& value : component.value(QStringLiteral("categories")).toArray()) {
    if (!value.toString().isEmpty() && !part.categories.contains(value.toString())) {
      part.categories << value.toString();
    }
  }
  if (part.categories.isEmpty() && !part.category.isEmpty()) {
    part.categories << part.category;
  }
  for (const QJsonValue& value : component.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    PartGroupPath path;
    path.category = str(group, "category");
    for (const QJsonValue& name : group.value(QStringLiteral("path")).toArray()) {
      path.names << name.toString();
    }
    for (const QJsonValue& at : group.value(QStringLiteral("order")).toArray()) {
      path.order << at.toInt();
    }
    if (!groupKey(path.names).isEmpty()) {
      part.groups.append(path);
    }
  }
  if (part.groups.isEmpty()) {
    // An answer without groups: each category a group at the top.
    for (const QString& category : part.categories) {
      part.groups.append(PartGroupPath{category, {category}, {0}});
    }
  }
  part.standard = str(component, "standard");
  part.description = str(component, "description");
  part.designation = str(component, "designation");
  for (const QJsonValue& keyword : component.value(QStringLiteral("keywords")).toArray()) {
    part.keywords << keyword.toString();
  }
  part.supplier = str(component, "supplier");
  part.partNumber = str(component, "part_number");
  part.suppliers = componentSuppliers(component);
  part.license = str(component, "license");
  part.unitSystem = str(component, "unit_system");
  part.standardsRegions = standardsRegionsOf(component.value(QStringLiteral("standards_regions")));
  part.nonPrintable = component.value(QStringLiteral("non_printable")).toBool();
  const QJsonValue preview = component.value(QStringLiteral("preview"));
  part.preview = preview.isBool() ? preview.toBool() : true;
  part.table = component.value(QStringLiteral("configurations")).toObject();
  build::Part shape;
  shape.build = component.value(QStringLiteral("build")).toObject();
  // Its Build systems and its mount frames' (mitcad#3997): one System
  // choice filters the boards, the snaps and all made for a system.
  part.system = pickerSystems(shape.systemText(), mountSystemsOf(component.value(QStringLiteral("mounts"))));
  part.sizes = shape.sizeText();
  if (part.sizes.isEmpty()) {
    part.sizes = part.standard;
  }
  if (part.name.isEmpty()) {
    part.name = part.component;
  }
  part.match = component.value(QStringLiteral("match")).toInt();
  part.key = partId(part);
  return part;
}

// The picker's group of the ways of joining profiles (mitcad#7472): they
// are in none of the library's categories.
static PartGroupPath connectionGroup() {
  return PartGroupPath{QStringLiteral("connections"), {QObject::tr("Connections")}, {0}};
}

QList<PickerPart> pickerParts(const QJsonObject& answer) {
  QList<PickerPart> parts;
  QHash<QString, PickerPart> libraries;
  for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
    const PickerPart part = pickerPart(value.toObject());
    libraries.insert(part.library, part);
    parts.append(part);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("refused")).toArray()) {
    // {id, name, library, reason}
    const QJsonObject entry = value.toObject();
    PickerPart part;
    part.library = str(entry, "library");
    part.component = str(entry, "id");
    part.name = str(entry, "name").isEmpty() ? part.component : str(entry, "name");
    part.unitSystem = str(entry, "unit_system");
    part.standardsRegions = standardsRegionsOf(entry.value(QStringLiteral("standards_regions")));
    part.refused = str(entry, "reason").isEmpty() ? QObject::tr("does not fit") : str(entry, "reason");
    if (const QString needs = cloudlibrary::needsMitcadOf(entry); !needs.isEmpty()) {
      part.refused = needs;
      part.refusedVersion = true;
    }
    const auto known = libraries.constFind(part.library);
    if (known != libraries.cend()) {
      part.libraryName = known->libraryName;
      part.url = known->url;
      part.rev = known->rev;
      part.version = known->version;
    }
    part.key = partId(part);
    parts.append(part);
  }
  // The refused connections (mitcad#7472), as they are listed.
  for (const QJsonValue& value : answer.value(QStringLiteral("refused_connections")).toArray()) {
    const QJsonObject entry = value.toObject();
    PickerPart part = pickerPart(entry);
    part.key = QStringLiteral("connection:") + part.key;
    part.groups = {connectionGroup()};
    part.refused = str(entry, "reason").isEmpty() ? QObject::tr("does not fit") : str(entry, "reason");
    if (const QString needs = cloudlibrary::needsMitcadOf(entry); !needs.isEmpty()) {
      part.refused = needs;
      part.refusedVersion = true;
    }
    parts.append(part);
  }
  return parts;
}

PickerPart pickerPart(const build::Part& source) {
  PickerPart part;
  if (source.connection) {
    part.category = connectionGroup().category;
    part.categories = {part.category};
    part.groups = {connectionGroup()};
    part.description = source.description;
  }
  part.key = source.key;
  part.library = source.library;
  part.url = source.url;
  part.rev = source.rev;
  part.version = source.version;
  part.component = source.component;
  part.config = source.config;
  part.rowPreview = source.ownPreview;
  part.defaultRow = source.defaultRow;
  part.table = source.table;
  // BUILD gives a part cut to length its length: not an option chosen in
  // the picker (mitcad#1950).
  part.lengthParameter =
      str(source.build.value(QStringLiteral("length")).toObject(), "parameter");
  part.name = source.name;
  part.designation = source.designation;
  part.supplier = source.supplier;
  part.partNumber = source.partNumber;
  // A tile of one row: the suppliers of that row (mitcad#949).
  part.suppliers = rowPartSuppliers(source.table, source.config, source.supplier);
  // Its mount frames' systems beside its Build systems (mitcad#3997), as a
  // library_search tile's.
  part.system = pickerSystems(source.systemText(), mountSystemsOf(source.mounts));
  QStringList sizes;
  if (!source.sizeText().isEmpty()) {
    sizes << source.sizeText();
  }
  if (!source.config.isEmpty() && !sizes.contains(source.config)) {
    sizes << source.config;
  }
  // Timber's less common sizes are marked (mitcad#478); the standard
  // ones come first in the catalog.
  if (source.lessCommon()) {
    sizes << QObject::tr("less common");
  }
  part.sizes = sizes.join(QStringLiteral(", "));
  return part;
}

QList<PickerPart> pickerParts(const QVector<build::Part>& parts) {
  // The fields a BUILD part does not keep: one search of every library.
  QHash<QString, PickerPart> known;
  const QJsonObject answer = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_search")},
                                             {QStringLiteral("unlicensed"), true}});
  logLibraryClones(answer); // which clones it read (mitcad#1436)
  for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
    const PickerPart found = pickerPart(value.toObject());
    known.insert(partId(found), found);
  }
  QList<PickerPart> out;
  for (const build::Part& source : parts) {
    PickerPart part = pickerPart(source);
    const auto found = known.constFind(partId(part));
    if (found != known.cend()) {
      part.libraryName = found->libraryName;
      part.category = found->category;
      part.categories = found->categories;
      part.groups = found->groups;
      part.standard = found->standard;
      part.description = found->description;
      part.keywords = found->keywords;
      part.license = found->license;
      part.nonPrintable = found->nonPrintable;
      part.preview = found->preview;
      part.unitSystem = found->unitSystem;
      part.standardsRegions = found->standardsRegions;
      // A tile of the component (no row): its rows' suppliers.
      if (part.config.isEmpty()) {
        part.suppliers = supplierChoices({part.suppliers, found->suppliers});
      }
    }
    out.append(part);
  }
  return out;
}

QList<PickerPart> waitingAtJunction(const QJsonObject& junction) {
  const QJsonObject answer = libraryCommand({{QStringLiteral("cmd"), QStringLiteral("library_build_candidates")},
                                             {QStringLiteral("junction"), junction}});
  if (answer.contains(QStringLiteral("error"))) {
    qWarning().noquote() << QStringLiteral("Part picker: no candidates: %1")
                                .arg(answer.value(QStringLiteral("error"))
                                         .toObject()
                                         .value(QStringLiteral("message"))
                                         .toString());
  }
  QList<PickerPart> waiting = pickerParts(fittingAnswer(answer));
  // Those that can be placed are the catalog's, with its keys.
  waiting.removeIf([](const PickerPart& part) { return part.refused.isEmpty(); });
  return waiting;
}

// ---------------------------------------------------------------------------
// PartGridModel

PartGridModel::PartGridModel(QObject* parent) : QAbstractListModel(parent) {
  // The pictures come a few at a time, read and decoded on another thread
  // (mitcad#7269), so that the grid never waits for them: the first ones are
  // asked for once every tile in sight has been painted.
  m_loader.setInterval(0);
  m_loader.setSingleShot(true);
  connect(&m_loader, &QTimer::timeout, this, [this] { loadSome(); });
}

void PartGridModel::setShown(const QList<PickerPart>& shownParts, const QHash<QString, int>& counts) {
  beginResetModel();
  m_shown = shownParts;
  m_counts = counts;
  // What the tiles left wanted holds nobody up.
  m_wanted.clear();
  m_waiting.clear();
  endResetModel();
}

void PartGridModel::setPictures(const QHash<QString, PickerPart>& changed) {
  for (int row = 0; row < m_shown.size(); ++row) {
    const auto found = changed.constFind(m_shown.at(row).key);
    if (found == changed.cend()) {
      continue;
    }
    takePicture(m_shown[row], found.value());
    const QModelIndex at = index(row);
    emit dataChanged(at, at, {kImageRole, kNoImageRole, kPreviewRole});
  }
}

void PartGridModel::refreshStars() {
  if (!m_shown.isEmpty()) {
    emit dataChanged(index(0), index(static_cast<int>(m_shown.size()) - 1), {kStarRole});
  }
}

const PickerPart* PartGridModel::part(int row) const {
  return row >= 0 && row < m_shown.size() ? &m_shown.at(row) : nullptr;
}

int PartGridModel::rowOf(const QString& key) const {
  if (key.isEmpty()) {
    return -1;
  }
  for (int row = 0; row < m_shown.size(); ++row) {
    if (m_shown.at(row).key == key) {
      return row;
    }
  }
  return -1;
}

int PartGridModel::rowCount(const QModelIndex& parent) const {
  return parent.isValid() ? 0 : static_cast<int>(m_shown.size());
}

QVariant PartGridModel::data(const QModelIndex& index, int role) const {
  const PickerPart* shown = part(index.row());
  if (shown == nullptr) {
    return {};
  }
  switch (role) {
  case Qt::DisplayRole:
    return shown->name;
  case Qt::AccessibleTextRole:
    return QStringList{shown->name, shown->level, shown->sizes}.join(QLatin1Char(' ')).simplified();
  case Qt::ToolTipRole:
    // The hover's details for the native grid; PartGrid takes the Qt
    // view's tooltips and shows its own hover.
    return partDetails(*shown, m_counts.value(shown->key), false);
  case kPreviewRole:
    return hasImage(*shown) ? QVariant::fromValue(readImage(*shown)) : QVariant();
  case kNoImageRole: {
    // None in the library, or read and found unreadable; a picture not read
    // yet is still loading.
    if (!hasImage(*shown)) {
      return true;
    }
    const QHash<QString, QImage>& cache = imageCache();
    const auto read = cache.constFind(imageKey(*shown));
    return read != cache.cend() && read->isNull();
  }
  case kKeyRole:
    return shown->key;
  case kSizesRole:
    return shown->sizes.isEmpty() ? shown->system : shown->sizes;
  case kCountRole:
    return m_counts.value(shown->key);
  case kLevelRole:
    return shown->level;
  case kStarRole:
    return starredTile(*shown);
  case kRefusedRole:
    return shown->refused;
  case kImageRole: {
    const QString key = imageKey(*shown);
    const auto scaled = m_scaled.constFind(key);
    if (scaled != m_scaled.cend()) {
      return QVariant::fromValue(scaled.value());
    }
    const QHash<QString, QImage>& cache = imageCache();
    const auto read = cache.constFind(key);
    if (read != cache.cend()) {
      QPixmap tile;
      if (!read->isNull()) {
        // At the screen's pixels, drawn at the tile's size (TileDelegate
        // divides by the ratio; the native grid sets its points): sharp on
        // a high-density screen.
        const qreal ratio = std::max<qreal>(1.0, qApp->devicePixelRatio());
        const int pixels = qRound(m_tileSize * ratio);
        tile = QPixmap::fromImage(read->scaled(pixels, pixels, Qt::KeepAspectRatio, Qt::SmoothTransformation));
        tile.setDevicePixelRatio(ratio);
      }
      m_scaled.insert(key, tile);
      return QVariant::fromValue(tile);
    }
    // Asked the first time a view paints the tile: only the tiles in sight.
    wantPicture(*shown);
    return {};
  }
  default:
    return {};
  }
}

bool PartGridModel::setData(const QModelIndex& index, const QVariant& value, int role) {
  const PickerPart* shown = part(index.row());
  if (role != kStarRole || shown == nullptr) {
    return false;
  }
  // Only a request: PartGrid stars the tile (PartFavourites) and the stars
  // are shown again from there (refreshStars).
  if (value.toBool() != starredTile(*shown)) {
    const QString key = shown->key;
    emit starRequested(key);
  }
  return true;
}

QImage PartGridModel::image(const PickerPart& shownPart) const {
  const QImage kept = imageCache().value(imageKey(shownPart));
  if (kept.isNull()) {
    wantPicture(shownPart);
  }
  return kept;
}

void PartGridModel::wantPicture(const PickerPart& shownPart) const {
  const QString key = imageKey(shownPart);
  if (!hasImage(shownPart) || imageCache().contains(key) || m_waiting.contains(key) || m_reading.contains(key) ||
      heldPicture(shownPart)) {
    return;
  }
  m_waiting.insert(key, shownPart);
  m_wanted.append(key);
  if (!m_loader.isActive()) {
    m_loader.start();
  }
}

void PartGridModel::setTileSize(int size) {
  if (size == m_tileSize) {
    return;
  }
  m_tileSize = size;
  m_scaled.clear();
  if (!m_shown.isEmpty()) {
    emit dataChanged(index(0), index(static_cast<int>(m_shown.size()) - 1), {kImageRole});
  }
}

void PartGridModel::loadSome() {
  if (!m_reading.isEmpty()) {
    return; // the reading under way goes on with them as it ends
  }
  // The newest wishes first: the tiles in sight after a scroll.
  QList<TilePicture> batch;
  while (batch.size() < kPicturesAtOnce && !m_wanted.isEmpty()) {
    const auto waiting = m_waiting.find(m_wanted.takeLast());
    if (waiting == m_waiting.end()) {
      continue;
    }
    const TilePicture wanted = wantedPicture(waiting.value());
    m_waiting.erase(waiting);
    batch.append(wanted);
    m_reading.insert(wanted.key);
  }
  if (batch.isEmpty()) {
    return;
  }
  runBackgroundCheck(
      this, QStringLiteral("component pictures"), [batch] { return readTilePictures(batch, libraryCommand); },
      [this](const QList<TilePictureRead>& pictures) {
        for (const TilePictureRead& read : pictures) {
          keepPicture(read);
        }
        const QSet<QString> read = std::exchange(m_reading, {});
        for (int row = 0; row < m_shown.size(); ++row) {
          if (read.contains(imageKey(m_shown.at(row)))) {
            const QModelIndex changed = index(row);
            emit dataChanged(changed, changed, {kImageRole, kNoImageRole});
          }
        }
        emit picturesRead();
        loadSome();
      });
}

// ---------------------------------------------------------------------------
// PartGrid

const QString PartGrid::kFavourites = QStringLiteral(":favourites");
const QString PartGrid::kInDesign = QStringLiteral(":design");
const QString PartGrid::kAll = QStringLiteral(":all");
const QString PartGrid::kOther = QStringLiteral(":other");

PartGrid::PartGrid(QWidget* parent) : QWidget(parent), m_group(kAll) {
  m_tile = std::clamp(QSettings().value(kTileSizeKey, kDefaultTile).toInt(), kMinTile, kMaxTile);
  auto* layout = new QHBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);

  auto* left = new QVBoxLayout;
#ifdef MITCAD_MAC_UI
  m_groups = new QTreeWidget; // styleListTree's PanelRowDelegate paints the band
#else
  // The selected group as the accent's rounded band (mitcad#5611).
  m_groups = new GroupListTree;
#endif
  m_groups->setObjectName(QStringLiteral("partPickerGroups"));
  m_groups->setHeaderHidden(true);
  m_groups->setColumnCount(1);
  m_groups->setRootIsDecorated(true);
  panel::setCompactIndentation(m_groups, panel::Indent::Tree);
  m_groups->setUniformRowHeights(true);
  m_groups->setIconSize(uiIconSize(16, 16));
  m_groups->setMinimumWidth(160);
  m_groups->setMaximumWidth(240);
  m_groups->setToolTip(tr("A group lists its subgroups' components; its star stars them all and puts them first (%1)")
                           .arg(QKeySequence(QStringLiteral("Ctrl+Shift+D")).toString(QKeySequence::NativeText)));
  mac::styleListTree(m_groups);
  m_groups->setItemDelegate(new GroupDelegate(m_groups));
#ifdef MITCAD_MAC_UI
  m_groups->setMouseTracking(true);
#endif
  auto* groupsLabel = new QLabel(tr("Gr&oups:"));
  groupsLabel->setBuddy(m_groups);
  left->addWidget(groupsLabel);
#ifdef MITCAD_MAC_UI
  groupsLabel->hide();
#endif
  left->addWidget(m_groups, 1);
  layout->addLayout(left);

  auto* right = new QVBoxLayout;
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("partPickerSearch"));
  // Magnifier, and examples that find something (mitcad#7929).
  //: Keep M5x20, DIN 912 and hinge as they are: the search reads the
  //: components' own names, which are English.
  m_search->setPlaceholderText(tr("Search: name, standard, size (M5x20, DIN 912, hinge)"));
  m_search->setAccessibleName(tr("Search"));
  m_search->setClearButtonEnabled(true);
#ifndef MITCAD_MAC_UI
  m_search->addAction(themeIcon(QStringLiteral("search")), QLineEdit::LeadingPosition);
#endif
  mac::styleSearchField(m_search, m_search->placeholderText());
  // The search as wide as the tiles with Filters at its end, and the filters
  // in use under it (mitcad#7929, PartFilters.hpp).
  m_filters = new PartFilters;
  right->addLayout(makeSearchRow(m_search, m_filters->button()));
  right->addWidget(m_filters);
  makeFilters();
  m_size = new QSlider(Qt::Horizontal);
  m_size->setObjectName(QStringLiteral("partPickerTileSize"));
  m_size->setRange(kMinTile, kMaxTile);
  m_size->setSingleStep(8);
  m_size->setPageStep(32);
  m_size->setValue(m_tile);
  m_size->setFixedWidth(120);
  m_size->setAccessibleName(tr("Tile size"));
  m_filters->setTrailing(m_size);
  // The fields without a label of their own keep their access keys.
  const auto reach = [this](const QString& label, QWidget* field) {
    const QKeySequence key = QKeySequence::mnemonic(label);
    if (key.isEmpty()) {
      return QString();
    }
    auto* shortcut = new QShortcut(key, this);
    const auto focus = [field] { field->setFocus(Qt::ShortcutFocusReason); };
    connect(shortcut, &QShortcut::activated, field, focus);
    connect(shortcut, &QShortcut::activatedAmbiguously, field, focus);
    return QStringLiteral(" (%1)").arg(key.toString(QKeySequence::NativeText));
  };
  m_search->setToolTip(tr("Search the components") + reach(tr("&Search"), m_search));
  m_size->setToolTip(tr("The size of the pictures") + reach(tr("&Tiles"), m_size));
  // A misspelled word searched for as the nearest one known.
  m_corrected = new QLabel;
  m_corrected->setObjectName(QStringLiteral("partPickerCorrected"));
  m_corrected->setTextFormat(Qt::PlainText);
  m_corrected->hide();
  right->addWidget(m_corrected);

  m_model = new PartGridModel(this);
  m_model->setTileSize(m_tile);
  m_view = new QListView;
  m_view->setObjectName(QStringLiteral("partPickerGrid"));
  m_view->setModel(m_model);
  m_view->setItemDelegate(new TileDelegate(&m_tile, &m_current, m_view));
  m_view->setViewMode(QListView::IconMode);
  m_view->setFlow(QListView::LeftToRight);
  m_view->setWrapping(true);
  m_view->setResizeMode(QListView::Adjust);
  m_view->setMovement(QListView::Static);
  m_view->setUniformItemSizes(true);
  m_view->setSelectionMode(QAbstractItemView::SingleSelection);
  m_view->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_view->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
  m_view->setMouseTracking(true);
  m_view->setDragEnabled(false);
  m_view->setMinimumWidth(tileBox(kMaxTile, fontMetrics()).width() + 40);
#ifdef MITCAD_MAC_UI
  m_view->setFrameShape(QFrame::NoFrame);
  m_view->setAttribute(Qt::WA_MacShowFocusRect, false);
#endif
  // Why it lists nothing, and what helps.
  m_empty = new EmptyListNote(m_view);
  connect(m_empty, &EmptyListNote::pressed, this, [this](EmptyAction action) {
    m_view->setFocus();
    if (action == EmptyAction::ShowAll) {
      m_filters->clearAll();
    } else if (action == EmptyAction::AllComponents) {
      showGroup(kAll);
    } else {
      emit emptyPressed(action);
    }
  });
  right->addWidget(m_view, 1);
  layout->addLayout(right, 1);
  setTileSize(m_tile);
  // The native macOS frontend presents this widget as a catalogue: the
  // groups as a source list, these rows and an AppKit tile grid reading
  // the tiles' roles (docs/native-macos-ui.md, mitcad#813). Plain
  // properties: no effect on the Qt presentation.
  setProperty("nativeTileCatalogue", true);
  m_view->setProperty("nativeTileKeyRole", PartGridModel::kKeyRole);
  m_view->setProperty("nativeTileImageRole", PartGridModel::kImageRole);
  m_view->setProperty("nativeTilePreviewRole", PartGridModel::kPreviewRole);
  m_view->setProperty("nativeTileSubtitleRole", PartGridModel::kSizesRole);
  m_view->setProperty("nativeTileStarRole", PartGridModel::kStarRole);
  m_view->setProperty("nativeTileBadgeRole", PartGridModel::kCountRole);
  m_view->setProperty("nativeTileDisabledRole", PartGridModel::kRefusedRole);
  m_groups->setProperty("nativeGroupKeyRole", int(Qt::UserRole));
  // A group with no part under the filters, greyed (mitcad#1015).
  m_groups->setProperty("nativeGroupDimmedRole", kEmptyGroupRole);
#ifdef MITCAD_MAC_UI
  m_groups->setProperty("nativeStarRole", kGroupStarRole);
  m_groups->setProperty("nativeStarMethod", QByteArray("toggleGroupStar"));
#endif

  // The larger picture with the part's supplier, part number, library and
  // licence while the mouse rests on a tile.
  m_hover = new QFrame(this, Qt::ToolTip);
  m_hover->setObjectName(QStringLiteral("partPickerHover"));
  m_hover->setFrameShape(QFrame::StyledPanel);
  m_hover->setAttribute(Qt::WA_TransparentForMouseEvents);
  m_hover->setAttribute(Qt::WA_ShowWithoutActivating);
  auto* hoverLayout = new QVBoxLayout(m_hover);
  m_hoverImage = new QLabel;
  m_hoverImage->setAlignment(Qt::AlignCenter);
  m_hoverText = new QLabel;
  m_hoverText->setTextFormat(Qt::RichText);
  m_hoverText->setWordWrap(true);
  m_hoverText->setMaximumWidth(320);
  hoverLayout->addWidget(m_hoverImage);
  hoverLayout->addWidget(m_hoverText);
  m_hover->hide();
  connect(m_model, &PartGridModel::picturesRead, this, [this] {
    // The picture of the tile hovered came after its hover.
    const PickerPart* hovered = m_hoverKey.isEmpty() ? nullptr : m_model->part(m_model->rowOf(m_hoverKey));
    if (hovered == nullptr || !m_hover->isVisible() || !m_hoverImage->isHidden()) {
      return;
    }
    if (const QImage picture = m_model->image(*hovered); !picture.isNull()) {
      showHoverPicture(picture);
      placeHover();
    }
  });

  auto* starAction = new QAction(tr("Star"), this);
  starAction->setShortcut(QKeySequence(QStringLiteral("Ctrl+D")));
  starAction->setShortcutContext(Qt::WidgetWithChildrenShortcut);
  addAction(starAction);
  auto* groupStarAction = new QAction(tr("Star Group"), this);
  groupStarAction->setShortcut(QKeySequence(QStringLiteral("Ctrl+Shift+D")));
  groupStarAction->setShortcutContext(Qt::WidgetWithChildrenShortcut);
  addAction(groupStarAction);
  connect(starAction, &QAction::triggered, this, &PartGrid::toggleStar);
  connect(groupStarAction, &QAction::triggered, this, &PartGrid::toggleGroupStar);
  // A tile's star from the native grid (PartGridModel::setData).
  connect(m_model, &PartGridModel::starRequested, this, [this](const QString& key) { star(key); });

  connect(m_groups, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* current) {
    if (m_filling || current == nullptr) {
      return;
    }
    const QString chosen = current->data(0, Qt::UserRole).toString();
    if (chosen != m_group) {
      m_group = chosen;
      const PartGroupTree::Node* node = m_tree.node(chosen);
      m_groupPath = node != nullptr ? node->group : PartGroupPath();
      // An empty group chosen before hides now (mitcad#1015): its row
      // goes after the click.
      m_choosingGroup = true;
      refill(true);
      m_choosingGroup = false;
    }
  });
  connect(m_groups, &QTreeWidget::itemCollapsed, this, [this](QTreeWidgetItem* item) { groupFolded(item, true); });
  connect(m_groups, &QTreeWidget::itemExpanded, this, [this](QTreeWidgetItem* item) { groupFolded(item, false); });
  // The search once the typing pauses (mitcad#3997): a whole refill, or the
  // browser's library_search, on every key stalled the typing.
  m_typing = new TypingPause(
      [this](const QString& text) {
        if (!m_externalSearch) {
          qInfo().noquote() << QStringLiteral("Part picker search '%1'").arg(text);
          matchSearch();
          refill(true);
        }
        emit searchChanged(text);
      },
      this);
  connect(m_search, &QLineEdit::textChanged, this, [this](const QString& text) { m_typing->typed(text); });
  connect(m_size, &QSlider::valueChanged, this, [this](int value) {
    setTileSize(value);
    QSettings().setValue(kTileSizeKey, value);
  });
  connect(m_view->selectionModel(), &QItemSelectionModel::currentChanged, this, [this](const QModelIndex& index) {
    if (m_filling) {
      return;
    }
    const QString key = index.data(PartGridModel::kKeyRole).toString();
    if (key != m_current) {
      m_current = key;
      emit currentChanged(m_current);
    }
  });
  connect(m_view, &QListView::clicked, this, [this](const QModelIndex& index) {
    if (m_starHit) {
      m_starHit = false;
      return;
    }
    emit clicked(index.data(PartGridModel::kKeyRole).toString());
  });
  connect(m_view, &QListView::doubleClicked, this, [this](const QModelIndex& index) {
    emit activated(index.data(PartGridModel::kKeyRole).toString());
  });
  // A star changes only the star (mitcad#517): the tiles and the groups
  // stay where they are; the starred-first order applies when the list is
  // made again (the picker opens, the group, the search or the system
  // changes).
  connect(&PartFavourites::instance(), &PartFavourites::changed, this, [this] { refreshStars(); });
  m_search->installEventFilter(this);
  m_view->installEventFilter(this);
  m_view->viewport()->installEventFilter(this);
  m_groups->installEventFilter(this); // its keys (keyHeld)
  m_groups->viewport()->installEventFilter(this);
  fillGroups();
  fillSystems();
  fillChoices();
}

void PartGrid::setParts(const QList<PickerPart>& parts) {
  m_parts = parts;
  m_partsSet = true;
  m_matchItems = {};
  matchSearch();
  // The filters first: the groups' counts are under them (mitcad#1015).
  fillSystems();
  fillSuppliers();
  fillChoices();
  fillGroups();
  refill(false);
}

int PartGrid::setPictures(const QList<PickerPart>& parts) {
  QHash<QString, PickerPart> given;
  for (const PickerPart& part : parts) {
    given.insert(part.key, part);
  }
  QHash<QString, PickerPart> changed;
  for (PickerPart& listed : m_parts) {
    const auto found = given.constFind(listed.key);
    if (found != given.cend() && takePicture(listed, found.value())) {
      changed.insert(listed.key, listed);
    }
  }
  if (!changed.isEmpty()) {
    m_model->setPictures(changed);
  }
  return static_cast<int>(changed.size());
}

int PartGrid::scrolled() const { return m_view->verticalScrollBar()->value(); }

void PartGrid::scrollBack(int value) {
  // The scroll range is the new tiles' once they are laid out.
  m_view->doItemsLayout();
  m_view->verticalScrollBar()->setValue(value);
}

void PartGrid::setOtherParts(const QList<PickerPart>& parts) {
  const auto inShown = [this](const PickerPart& part) {
    if (m_group == kInDesign) {
      return countOf(part) > 0;
    }
    if (m_group == kOther) {
      return part.groups.isEmpty();
    }
    return inShownGroup(part);
  };
  if (m_group != kAll && m_group != kFavourites && std::none_of(parts.begin(), parts.end(), inShown)) {
    qInfo().noquote() << QStringLiteral("Part picker group %1 has none of the parts: All components")
                             .arg(groupName(m_group));
    m_group = kAll;
  }
  setParts(parts);
}

void PartGrid::setUsedParts(const QList<UsedPart>& used) {
  m_used.set(used);
  QStringList listed;
  for (const UsedPart& usedPart : used) {
    if (usedPart.count <= 0) {
      continue;
    }
    QStringList rows;
    for (const UsedPart::Row& row : usedPart.rows) {
      rows << QStringLiteral("%1 x%2").arg(row.config).arg(row.count);
    }
    QString entry = QStringLiteral("%1/%2 x%3").arg(usedPart.library, usedPart.component).arg(usedPart.count);
    if (!rows.isEmpty()) {
      entry += QStringLiteral(" [%1]").arg(rows.join(QStringLiteral(", ")));
    }
    listed << entry;
  }
  qInfo().noquote() << QStringLiteral("Part picker in this design: %1 parts%2")
                           .arg(listed.size())
                           .arg(listed.isEmpty() ? QString() : QStringLiteral(": ") + listed.join(QStringLiteral(", ")));
  fillGroups();
  refill(false);
}

void PartGrid::setCurrent(const QString& key, bool notify) {
  const int row = m_model->rowOf(key);
  m_filling = true;
  if (row >= 0) {
    const QModelIndex index = m_model->index(row);
    m_view->setCurrentIndex(index);
    m_view->scrollTo(index);
    m_current = key;
  } else {
    m_view->selectionModel()->clear();
    m_current.clear();
  }
  m_filling = false;
  if (notify) {
    emit currentChanged(m_current);
  }
}

bool PartGrid::reveal(const QString& key, bool anyChoice) {
  setCurrent(key);
  if (key.isEmpty() || m_current == key) {
    return !key.isEmpty();
  }
  const auto listed = std::find_if(m_parts.cbegin(), m_parts.cend(),
                                   [&key](const PickerPart& part) { return part.key == key; });
  const bool byUnits = listed != m_parts.cend() && !unitsShow(m_unitsShown, listed->unitSystem);
  const bool byStandards = listed != m_parts.cend() && !standardsShow(m_standardsShown, listed->standardsRegions);
  if (byUnits || byStandards) {
    if (!anyChoice) {
      return false;
    }
    if (byUnits) {
      qInfo().noquote() << QStringLiteral("Part picker units both: they left out the part chosen");
      m_anyUnits = true;
      showUnits(UnitsShown::Both);
    }
    if (byStandards) {
      qInfo().noquote() << QStringLiteral("Part picker standards all: they left out the part chosen");
      m_anyStandards = true;
      showStandards(StandardsShown::All);
    }
    emit choiceChanged();
    refill(false);
    setCurrent(key);
    if (m_current == key) {
      return true;
    }
  }
  if (m_group != kAll) {
    qInfo().noquote() << QStringLiteral("Part picker group %1 has not the part chosen: All components").arg(groupName(m_group));
    m_group = kAll;
    fillGroups();
    refill(false);
    setCurrent(key);
  }
  if (m_current != key && !m_externalSearch && !m_search->text().isEmpty()) {
    qInfo().noquote() << QStringLiteral("Part picker search cleared: it left out the part chosen");
    {
      const QSignalBlocker quiet(m_search);
      m_search->clear();
    }
    matchSearch();
    refill(false);
    setCurrent(key);
  }
  return m_current == key;
}

void PartGrid::selectFirst(bool notify) {
  const PickerPart* first = m_model->part(0);
  setCurrent(first != nullptr ? first->key : QString(), notify);
}

const PickerPart* PartGrid::currentPart() const { return m_model->part(m_model->rowOf(m_current)); }

void PartGrid::showGroup(const QString& group) {
  QTreeWidgetItem* item = groupItem(group);
  if (item == nullptr) {
    item = groupItem(kAll);
  }
  if (item != nullptr) {
    m_groups->setCurrentItem(item);
  }
}

void PartGrid::setGroupShown(const QString& group) {
  m_group = group;
  m_groupPath = PartGroupPath();
}

QTreeWidgetItem* PartGrid::groupItem(const QString& group) const {
  for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
    if ((*it)->data(0, Qt::UserRole).toString() == group) {
      return *it;
    }
  }
  return nullptr;
}

bool PartGrid::inShownGroup(const PickerPart& part) const {
  return inGroup(part.groups, m_group);
}

void PartGrid::groupFolded(QTreeWidgetItem* item, bool folded) {
  if (m_filling || item == nullptr) {
    return;
  }
  const QString key = item->data(0, Qt::UserRole).toString();
  if (key.isEmpty() || key.startsWith(QLatin1Char(':'))) {
    return;
  }
  setGroupFolded(key, folded);
  qInfo().noquote() << QStringLiteral("Part picker group %1 %2")
                           .arg(groupName(key), folded ? QStringLiteral("folded") : QStringLiteral("unfolded"));
  emit placesChanged();
}

void PartGrid::setSystem(const QString& system) {
  const int found = m_system->findData(system);
  if (found < 0 || found == m_system->currentIndex()) {
    return;
  }
  {
    const QSignalBlocker quiet(m_system);
    m_system->setCurrentIndex(found);
  }
  m_filters->follow();
  refill(false);
}

QStringList PartGrid::shownKeys() const {
  QStringList keys;
  for (int row = 0; row < m_model->rowCount(); ++row) {
    keys << m_model->part(row)->key;
  }
  return keys;
}

QStringList PartGrid::keysInSight() const {
  QStringList keys;
  const QRect sight = m_view->viewport()->rect();
  for (int row = 0; row < m_model->rowCount(); ++row) {
    if (sight.intersects(m_view->visualRect(m_model->index(row)))) {
      keys << m_model->part(row)->key;
    }
  }
  return keys;
}

EmptyText PartGrid::sayEmpty(EmptyFacts facts) {
  facts.search = m_search->text().trimmed();
  facts.group = groupName(m_group);
  facts.all = m_group == kAll;
  facts.favorites = m_group == kFavourites;
  facts.hiddenHere = m_hiddenParts;
  facts.elsewhere = m_elsewhere;
  facts.hiddenElsewhere = m_hiddenElsewhere;
  const EmptyText text = emptyList(facts);
  placeEmpty();
  m_empty->showText(text);
  m_filters->setListShowsAll(text.action == EmptyAction::ShowAll);
  return text;
}

void PartGrid::clearEmpty() {
  m_empty->clear();
  m_filters->setListShowsAll(false);
}

void PartGrid::placeEmpty() {
  const int tiles = m_model->rowCount();
  m_empty->leaveTop(tiles > 0 ? m_view->visualRect(m_model->index(tiles - 1)).bottom() + 1 : 0);
}

void PartGrid::toggleStar() {
  if (!m_current.isEmpty()) {
    star(m_current);
  }
}

void PartGrid::toggleGroupStar() { starGroup(m_group); }

void PartGrid::star(const QString& key) {
  for (const PickerPart& listed : m_parts) {
    if (listed.key != key) {
      continue;
    }
    // Only this tile: a row is starred by itself (mitcad#491).
    const bool on = !starredTile(listed);
    const QString which =
        listed.config.isEmpty() ? listed.component : QStringLiteral("%1 (%2)").arg(listed.component, listed.config);
    qInfo().noquote() << QStringLiteral("Part picker star %1 %2").arg(which, on ? QStringLiteral("on") : QStringLiteral("off"));
    PartFavourites::instance().setStarred(listed.library, listed.component, listed.config, listed.defaultRow, on);
    return;
  }
}

void PartGrid::starGroup(const QString& group) {
  // Only the libraries' groups; Favourites, In this design and All parts
  // keep their places.
  if (group.isEmpty() || group.startsWith(QLatin1Char(':'))) {
    return;
  }
  // The group and its subgroups (mitcad#527); turned off, also the stars
  // kept by a category's id before the groups were a tree.
  const bool on = !groupStarred(group);
  QStringList keys = m_tree.subtree(group);
  if (keys.isEmpty()) {
    keys << group;
  }
  if (!on) {
    for (const QString& key : QStringList(keys)) {
      if (const PartGroupTree::Node* node = m_tree.node(key)) {
        keys << node->categories;
      }
    }
  }
  qInfo().noquote() << QStringLiteral("Part picker group star %1 %2")
                           .arg(group, on ? QStringLiteral("on") : QStringLiteral("off"));
  PartFavourites::instance().setGroupsStarred(keys, on);
}

bool PartGrid::groupStarred(const QString& group) const {
  const PartFavourites& favourites = PartFavourites::instance();
  if (favourites.groupStarred(group)) {
    return true;
  }
  const PartGroupTree::Node* node = m_tree.node(group);
  return node != nullptr && std::any_of(node->categories.begin(), node->categories.end(),
                                        [&favourites](const QString& id) { return favourites.groupStarred(id); });
}

QString PartGrid::groupName(const QString& group) const {
  if (group == kFavourites) {
    return tr("Favorites");
  }
  if (group == kInDesign) {
    return tr("In this design");
  }
  if (group == kAll) {
    return tr("All components");
  }
  if (group == kOther) {
    return tr("Other");
  }
  if (const PartGroupTree::Node* node = m_tree.node(group)) {
    return node->path;
  }
  if (groupKey(m_groupPath.names) == group) {
    QStringList labels;
    for (const QString& name : m_groupPath.names) {
      labels << groupLabel(name);
    }
    return labels.join(QLatin1Char('/'));
  }
  return groupLabel(group);
}

int PartGrid::countOf(const PickerPart& part) const {
  return m_used.of(part.library, part.component, part.config, part.defaultRow);
}

void PartGrid::fillGroups() {
  m_tree.clear();
  m_anyOther = false;
  m_anyInDesign = false;
  for (const PickerPart& listed : m_parts) {
    m_anyInDesign = m_anyInDesign || countOf(listed) > 0;
    if (listed.leftOut) {
      continue; // its groups come with it
    }
    if (listed.groups.isEmpty()) {
      m_anyOther = true;
    }
    for (const PartGroupPath& group : listed.groups) {
      m_tree.add(group);
    }
  }
  for (const PartGroupMore& more : m_more) {
    m_tree.add(more.group);
  }
  // The chosen group stays while a search or a filter empties it, so that
  // the search goes on inside it (mitcad#418); In this design and Other
  // likewise (shownGroups).
  const bool special = m_group.startsWith(QLatin1Char(':'));
  if (!special && !m_tree.contains(m_group) && groupKey(m_groupPath.names) == m_group) {
    m_tree.add(m_groupPath);
  }
  m_tree.finish();
  const bool known = m_group == kFavourites || m_group == kAll || m_group == kInDesign || m_group == kOther ||
                     m_tree.contains(m_group);
  if (!known) {
    m_group = kAll;
  }
  if (const PartGroupTree::Node* node = m_tree.node(m_group)) {
    m_groupPath = node->group;
  }
  findUncounted();
  showGroups(countGroups());
  m_groupsLogged = groupsText(true);
  qInfo().noquote() << QStringLiteral("Part picker groups: %1").arg(m_groupsLogged);
}

bool PartGrid::filtering() const {
  return !m_search->text().trimmed().isEmpty() || !supplierFilter().isEmpty() ||
         !m_system->currentData().toString().isEmpty();
}

QHash<QString, int> PartGrid::countGroups() const { return countGroups(passing()); }

QHash<QString, int> PartGrid::countGroups(const QList<bool>& passing) const {
  QHash<QString, int> counts;
  QList<QList<PartGroupPath>> candidates;
  QStringList systems;
  QList<QStringList> regions;
  const auto count = [this, &counts](const PickerPart& part, const QString& group) {
    if (inGroupOf(part, group)) {
      ++counts[group];
    }
  };
  for (qsizetype i = 0; i < m_parts.size(); ++i) {
    const PickerPart& listed = m_parts.at(i);
    if (!passing.value(i)) {
      continue;
    }
    count(listed, kFavourites);
    count(listed, kInDesign);
    if (unitsShow(m_unitsShown, listed.unitSystem) && standardsShow(m_standardsShown, listed.standardsRegions)) {
      count(listed, kAll);
      count(listed, kOther);
    }
    candidates.append(listed.groups);
    systems.append(listed.unitSystem);
    regions.append(listed.standardsRegions);
  }
  QList<QList<PartGroupPath>> grouped;
  for (const int at : underFilters(systems, regions, m_unitsShown, m_standardsShown).shown) {
    grouped.append(candidates.at(at));
  }
  // The libraries' groups, each with its subgroups' parts.
  const QHash<QString, int> inGroups = groupCounts(grouped);
  for (auto it = inGroups.cbegin(); it != inGroups.cend(); ++it) {
    counts.insert(it.key(), it.value());
  }
  if (!filtering()) {
    for (const PartGroupMore& more : m_more) {
      const int coming = toCome(more);
      counts[groupKey(more.group.names)] += coming;
      if (more.group.names.size() == 1) {
        counts[kAll] += coming;
      }
    }
  }
  return counts;
}

int PartGrid::toCome(const PartGroupMore& more) const {
  return choosing() && more.shown >= 0 ? more.shown : more.count;
}

int PartGrid::moreInGroupShown() const {
  int count = 0;
  if (!filtering()) {
    for (const PartGroupMore& more : m_more) {
      if (m_group == kAll ? more.group.names.size() == 1 : groupKey(more.group.names) == m_group) {
        count += toCome(more);
      }
    }
  }
  return count;
}

QSet<QString> PartGrid::shownGroups(const QHash<QString, int>& counts) const {
  QSet<QString> shown{kFavourites, kAll};
  if (m_anyInDesign || m_group == kInDesign) {
    shown.insert(kInDesign);
  }
  // Not while Units and Standards leave nothing in it.
  if ((m_anyOther && !(choosing() && counts.value(kOther) <= 0)) || m_group == kOther) {
    shown.insert(kOther);
  }
  for (const QString& top : m_tree.top()) {
    const QStringList keys = m_tree.subtree(top);
    for (const QString& key : keys) {
      shown.insert(key);
    }
  }
  // All parts always: the place a group none of the parts has goes back to.
  const QSet<QString> hidden =
      hiddenGroups(m_tree, counts, m_group, filtering(), QStringList{kFavourites, kInDesign, kOther});
  for (const QString& key : hidden) {
    shown.remove(key);
  }
  return shown;
}

QString PartGrid::rowName(const QString& group) const {
  if (group.startsWith(QLatin1Char(':'))) {
    return groupName(group);
  }
  const PartGroupTree::Node* node = m_tree.node(group);
  return node != nullptr ? node->name : groupLabel(group);
}

void PartGrid::showCount(QTreeWidgetItem* item, const QHash<QString, int>& counts) const {
  const QString key = item->data(0, Qt::UserRole).toString();
  const int count = counts.value(key);
  // Not known yet (m_uncounted): an ellipsis.
  const QString number = m_uncounted.contains(key) ? QString(QChar(0x2026)) : QString::number(count);
  const QString text = QStringLiteral("%1 (%2)").arg(rowName(key), number);
  if (item->text(0) != text) {
    item->setText(0, text);
  }
  if (item->data(0, kGroupCountRole).toInt() != count || !item->data(0, kGroupCountRole).isValid()) {
    item->setData(0, kGroupCountRole, count);
  }
  if (item->data(0, kEmptyGroupRole).toBool() != (count <= 0)) {
    item->setData(0, kEmptyGroupRole, count <= 0);
  }
}

void PartGrid::showGroups(const QHash<QString, int>& counts) {
  const QSet<QString> shown = shownGroups(counts);
  const QColor outline = palette().color(QPalette::PlaceholderText);
  // Starred groups first on each level, each class in the tree's order;
  // the empty ones left out (mitcad#1015).
  const auto ordered = [this, &shown](const QStringList& keys) {
    QStringList starred;
    QStringList rest;
    for (const QString& key : keys) {
      if (shown.contains(key)) {
        (groupStarred(key) ? starred : rest).append(key);
      }
    }
    return starred + rest;
  };
  const std::function<QTreeWidgetItem*(const QString&)> made = [&](const QString& key) {
    const PartGroupTree::Node* node = m_tree.node(key);
    auto* item = new QTreeWidgetItem;
    item->setData(0, Qt::UserRole, key);
    showCount(item, counts);
    item->setIcon(0, starIcon(groupStarred(key), outline));
#ifdef MITCAD_MAC_UI
    item->setData(0, kGroupStarRole, groupStarred(key));
#endif
    if (node != nullptr) {
      const QStringList children = ordered(node->children);
      for (const QString& child : children) {
        item->addChild(made(child));
      }
    }
    return item;
  };
  const auto addSpecial = [this, &shown, &counts](const QString& id, const QIcon& icon) {
    if (!shown.contains(id)) {
      return;
    }
    auto* item = new QTreeWidgetItem;
    item->setData(0, Qt::UserRole, id);
    showCount(item, counts);
    item->setIcon(0, icon);
    m_groups->addTopLevelItem(item);
  };
  const bool filling = m_filling;
  m_filling = true;
  m_groups->clear();
  addSpecial(kFavourites, starIcon(true, outline));
  addSpecial(kInDesign, blankIcon());
  addSpecial(kAll, blankIcon());
  const QStringList tops = ordered(m_tree.top());
  for (const QString& key : tops) {
    m_groups->addTopLevelItem(made(key));
  }
  addSpecial(kOther, blankIcon());
  m_groupRows = shown;
  // Folded as the user left them (mitcad#527); unfolded by default.
  const QSet<QString> folded = foldedGroups();
  for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
    if ((*it)->childCount() > 0) {
      (*it)->setExpanded(!folded.contains((*it)->data(0, Qt::UserRole).toString()));
    }
  }
  if (QTreeWidgetItem* current = groupItem(m_group)) {
    // A group inside a folded one: shown, the fold kept in the settings.
    for (QTreeWidgetItem* up = current->parent(); up != nullptr; up = up->parent()) {
      up->setExpanded(true);
    }
    m_groups->setCurrentItem(current);
  }
  m_filling = filling;
}

void PartGrid::updateGroups() { updateGroups(countGroups()); }

void PartGrid::updateGroups(const QHash<QString, int>& counts) {
  if (shownGroups(counts) != m_groupRows) {
    if (m_choosingGroup) {
      // Not under the click that chooses a group: its row stays where the
      // click found it until the click is done.
      QTimer::singleShot(0, this, [this] { updateGroups(); });
      return;
    }
    // The rows again, the list where it was.
    const int scrolled = m_groups->verticalScrollBar()->value();
    showGroups(counts);
    m_groups->doItemsLayout();
    m_groups->verticalScrollBar()->setValue(scrolled);
    if (QTreeWidgetItem* current = m_groups->currentItem()) {
      m_groups->scrollToItem(current);
    }
    emit placesChanged();
  } else {
    for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
      showCount(*it, counts);
    }
  }
  const QString text = groupsText(true);
  if (text != m_groupsLogged) {
    m_groupsLogged = text;
    qInfo().noquote() << QStringLiteral("Part picker groups: %1").arg(text);
  }
}

void PartGrid::fillSystems() {
  QStringList systems;
  for (const PickerPart& listed : std::as_const(m_parts)) {
    if (listed.leftOut) {
      continue;
    }
    // Each once, case aside (mitcad#3997: two libraries' "openGrid").
    for (const QString& one : listed.system.split(QStringLiteral(", "), Qt::SkipEmptyParts)) {
      if (!systems.contains(one.trimmed(), Qt::CaseInsensitive)) {
        systems << one.trimmed();
      }
    }
  }
  systems.sort(Qt::CaseInsensitive);
  const QString kept = m_system->currentData().toString();
  {
    const QSignalBlocker quiet(m_system);
    m_system->clear();
    m_system->addItem(tr("All"), QString());
    for (const QString& one : systems) {
      m_system->addItem(one, one);
    }
    m_system->setCurrentIndex(std::max(0, m_system->findData(kept)));
  }
  m_filters->setOffered(m_system, !systems.isEmpty());
}

void PartGrid::fillSuppliers() {
  QList<QList<PartSupplier>> lists;
  for (const PickerPart& listed : std::as_const(m_parts)) {
    if (!listed.leftOut) {
      lists.append(listed.suppliers);
    }
  }
  const QList<PartSupplier> suppliers = supplierChoices(lists);
  {
    const QSignalBlocker quiet(m_supplier);
    m_supplier->clear();
    m_supplier->addItem(tr("All"), QString());
    // The shops chosen in Preferences as one entry, when they are several
    // (mitcad#950).
    const PartSupplier yours = yourShopsChoice(suppliers, preferredShops());
    if (!yours.id.isEmpty()) {
      m_supplier->addItem(yours.name, yours.id);
    }
    for (const PartSupplier& one : suppliers) {
      m_supplier->addItem(one.name, one.id);
    }
    m_supplier->setCurrentIndex(std::max(0, m_supplier->findData(supplierChoiceFor(suppliers, m_wantedSupplier))));
  }
  m_filters->setOffered(m_supplier, !suppliers.isEmpty());
}

QString PartGrid::supplierFilter() const { return m_supplier->currentData().toString(); }

void PartGrid::setSupplierFilter(const QString& supplier) {
  const int at = std::max(0, m_supplier->findData(supplier));
  if (at == m_supplier->currentIndex()) {
    m_wantedSupplier = supplier;
    return;
  }
  // As the user's choice: kept, the tiles listed anew (takeFilters, which
  // tells a change by the supplier wanted before).
  m_supplier->setCurrentIndex(at);
}

void PartGrid::makeFilters() {
  // Each shows only where the parts give it something to choose (fillChoices,
  // fillSuppliers, fillSystems).
  m_units = new QComboBox;
  m_units->setObjectName(QStringLiteral("partPickerUnits"));
  // (In the enum's order, showUnits.)
  m_units->addItem(tr("All"), unitsName(UnitsShown::Both));
  m_units->addItem(tr("Metric only"), unitsName(UnitsShown::Metric));
  m_units->addItem(tr("Inch only"), unitsName(UnitsShown::Inch));
  m_units->setToolTip(
      tr("Metric or inch components; until you choose, as Default units for new designs in Preferences"));
  m_filters->addChoice(tr("U&nits:"), m_units, unitsName(UnitsShown::Both));
  m_standards = new QComboBox;
  m_standards->setObjectName(QStringLiteral("partPickerStandards"));
  // Its width from the start, whichever regions the parts bring later.
  qsizetype longest = 0;
  for (const StandardsShown one : allStandards()) {
    longest = std::max(longest, standardsLabel(one).size());
  }
  m_standards->setMinimumContentsLength(static_cast<int>(longest));
  m_standards->setToolTip(tr("Components to this region's standards and ISO; until you choose, your country's"));
  m_filters->addChoice(tr("St&andards:"), m_standards, static_cast<int>(StandardsShown::All));
  // The supplier (mitcad#949): kept in the settings.
  m_supplier = new QComboBox;
  m_supplier->setObjectName(QStringLiteral("partPickerSupplier"));
  m_supplier->setToolTip(tr("Only the components this supplier sells in some size"));
  m_supplier->addItem(tr("All"), QString());
  m_wantedSupplier = savedSupplierFilter();
  if (!m_wantedSupplier.isEmpty()) {
    // The one kept, or the shops chosen in Preferences (mitcad#950).
    qInfo().noquote() << QStringLiteral("Part picker supplier to start: %1").arg(m_wantedSupplier);
  }
  m_filters->addChoice(tr("Supplie&r:"), m_supplier, QString());
  m_filters->setOffered(m_supplier, false);
  m_system = new QComboBox;
  m_system->setObjectName(QStringLiteral("partPickerSystem"));
  m_system->setToolTip(tr("The system the components are made for: a profile slot system or a grid system"));
  m_filters->addChoice(tr("S&ystem:"), m_system, QString());

  connect(m_filters, &PartFilters::changed, this, &PartGrid::takeFilters);
  // The one already shown picked: a choice too (mitcad#7794), and nothing
  // to refill. Only the user's picks come here, after the change above.
  connect(m_units, &QComboBox::activated, this, [this] { keepUnits(); });
  connect(m_standards, &QComboBox::activated, this, [this] { keepStandards(); });
  // Show All goes with what it shows: the keys go on in the tiles.
  connect(m_filters, &PartFilters::showAllPressed, this, [this] { m_view->setFocus(); });
}

void PartGrid::takeFilters(const QList<QWidget*>& fields) {
  const bool units = fields.contains(m_units);
  const bool standards = fields.contains(m_standards);
  const bool system = fields.contains(m_system);
  const bool supplier = fields.contains(m_supplier) && supplierFilter() != m_wantedSupplier;
  if (units) {
    m_unitsShown = static_cast<UnitsShown>(std::max(0, m_units->currentIndex()));
    keepUnits();
  }
  if (standards) {
    m_standardsShown = static_cast<StandardsShown>(m_standards->currentData().toInt());
    keepStandards();
  }
  if (system) {
    const QString shown = m_system->currentData().toString();
    qInfo().noquote() << QStringLiteral("Part picker system %1").arg(shown.isEmpty() ? QStringLiteral("all") : shown);
  }
  if (supplier) {
    // Kept in the settings (mitcad#949).
    m_wantedSupplier = supplierFilter();
    saveSupplierFilter(m_wantedSupplier);
    qInfo().noquote() << QStringLiteral("Part picker supplier %1")
                             .arg(m_wantedSupplier.isEmpty() ? QStringLiteral("all") : m_wantedSupplier);
  }
  if (units || standards) {
    emit choiceChanged();
  }
  if (units || standards || system || supplier) {
    refill(true);
  }
  if (supplier) {
    emit supplierChanged(m_wantedSupplier);
  }
}

void PartGrid::dropStandardsKey() { m_filters->dropWindowKey(m_standards); }

void PartGrid::keepUnits() {
  m_anyUnits = false;
  if (saveUnits(m_unitsShown)) {
    qInfo().noquote() << QStringLiteral("Part picker units %1").arg(unitsName(m_unitsShown));
  }
}

void PartGrid::keepStandards() {
  m_anyStandards = false;
  if (saveStandards(m_standardsShown)) {
    qInfo().noquote() << QStringLiteral("Part picker standards %1").arg(standardsName(m_standardsShown));
  }
}

void PartGrid::fillChoices() {
  if (!m_anyUnits) {
    showUnits(savedUnits(GeneralSettings::load().newDesignUnits));
  }
  if (!m_anyStandards) {
    m_standardsShown = savedStandards();
  }
  showStandards(m_standardsShown);
  const bool units = m_externalSearch || std::any_of(m_parts.cbegin(), m_parts.cend(), [](const PickerPart& part) {
    return !unitsShow(UnitsShown::Metric, part.unitSystem) || !unitsShow(UnitsShown::Inch, part.unitSystem);
  });
  // International components alone give no region to choose.
  const bool standards = m_externalSearch || std::any_of(m_parts.cbegin(), m_parts.cend(), [](const PickerPart& part) {
    return std::any_of(part.standardsRegions.cbegin(), part.standardsRegions.cend(),
                       [](const QString& region) { return region != QLatin1String("international"); });
  });
  m_filters->setOffered(m_units, units);
  m_filters->setOffered(m_standards, standards);
}

void PartGrid::showUnits(UnitsShown shown) {
  m_unitsShown = shown;
  {
    const QSignalBlocker quiet(m_units);
    m_units->setCurrentIndex(static_cast<int>(shown));
  }
  m_filters->follow();
}

void PartGrid::showStandards(StandardsShown shown) {
  m_standardsShown = shown;
  QList<QStringList> regions;
  regions.reserve(m_parts.size());
  for (const PickerPart& listed : std::as_const(m_parts)) {
    regions << listed.standardsRegions;
  }
  const QList<StandardsShown> offered = standardsOffered(regions, shown);
  QList<StandardsShown> listed;
  for (int i = 0; i < m_standards->count(); ++i) {
    listed << static_cast<StandardsShown>(m_standards->itemData(i).toInt());
  }
  QSignalBlocker quiet(m_standards);
  // Left alone when they are the same: the list may be open while the parts
  // come page by page.
  if (offered != listed) {
    m_standards->clear();
    QStringList names;
    for (const StandardsShown one : offered) {
      m_standards->addItem(standardsLabel(one), static_cast<int>(one));
      names << standardsName(one);
    }
    qInfo().noquote() << QStringLiteral("Part picker standards listed: %1").arg(names.join(QStringLiteral(", ")));
  }
  m_standards->setCurrentIndex(static_cast<int>(offered.indexOf(shown)));
  quiet.unblock();
  m_filters->follow();
}

bool PartGrid::choicesApply(const QString& group) { return group != kFavourites && group != kInDesign; }

void PartGrid::showHidden(const PartsListing& listing, int others) {
  m_hiddenParts = listing.hidden + others;
  m_filters->setHiddenCount(m_hiddenParts);
  const auto hides = [this](int hidden) {
    return hidden > 0 ? QStringLiteral("%1 in %2").arg(hidden).arg(groupName(m_group)) : QStringLiteral("none");
  };
  const QString units =
      QStringLiteral("Part picker units %1 hide %2").arg(unitsName(m_unitsShown), hides(listing.byUnits));
  if (units != m_unitsLogged) {
    m_unitsLogged = units;
    qInfo().noquote() << units;
  }
  const QString standards = QStringLiteral("Part picker standards %1 hide %2; hidden in all %3")
                                .arg(standardsName(m_standardsShown), hides(listing.byStandards))
                                .arg(listing.hidden);
  if (standards != m_standardsLogged) {
    m_standardsLogged = standards;
    qInfo().noquote() << standards;
  }
  const QStringList inUse = m_filters->valuesInUse();
  const QString filters = QStringLiteral("Part picker filters: %1; %2 hidden in %3")
                              .arg(inUse.isEmpty() ? QStringLiteral("none") : inUse.join(QStringLiteral(", ")))
                              .arg(m_hiddenParts)
                              .arg(groupName(m_group));
  if (filters != m_filtersLogged) {
    m_filtersLogged = filters;
    qInfo().noquote() << filters;
  }
}

void PartGrid::findUncounted() {
  m_uncounted.clear();
  if (!choosing() || filtering()) {
    return;
  }
  for (const PartGroupMore& more : m_more) {
    if (more.count > 0 && more.shown < 0) {
      m_uncounted.insert(groupKey(more.group.names));
      m_uncounted.insert(kAll);
    }
  }
}

bool PartGrid::inGroupOf(const PickerPart& part, const QString& group) const {
  if (group == kAll) {
    return true;
  }
  if (group == kFavourites) {
    return starredTile(part);
  }
  if (group == kInDesign) {
    return countOf(part) > 0;
  }
  if (group == kOther) {
    return part.groups.isEmpty();
  }
  // The group's parts and its subgroups' (mitcad#527).
  return inGroup(part.groups, group);
}

namespace {

// A part as library_match reads it: a tile of one row with that row, else
// with all the rows of its component.
QJsonObject matchItem(const PickerPart& part) {
  QStringList groups;
  for (const PartGroupPath& group : part.groups) {
    groups << group.names.join(QLatin1Char(' '));
  }
  QJsonArray sizes;
  QStringList standards;
  QStringList other{part.system, part.config};
  const QString option = tableOptions(part.table).value(0);
  for (const QJsonValue& value : part.table.value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    const QString name = str(row, "name");
    if (!part.config.isEmpty() && name != part.config) {
      continue;
    }
    sizes.append(QJsonArray{name, option.isEmpty() ? QString() : rowOptionText(row, option)});
    for (const QJsonValue& standard : row.value(QStringLiteral("standards")).toArray()) {
      if (!standards.contains(standard.toString())) {
        standards << standard.toString();
      }
    }
  }
  // A BUILD part's size as its tile says it ("30x30").
  for (const QString& one : part.sizes.split(QStringLiteral(", "), Qt::SkipEmptyParts)) {
    const bool size = std::any_of(one.cbegin(), one.cend(), [](QChar c) { return c.isDigit(); });
    if (size && one != part.standard && one != part.config) {
      sizes.append(one);
    } else {
      other << one;
    }
  }
  return {{QStringLiteral("name"), part.name},
          {QStringLiteral("id"), part.component},
          {QStringLiteral("standard"), part.standard},
          {QStringLiteral("standards"), QJsonArray::fromStringList(standards)},
          {QStringLiteral("description"), part.description},
          {QStringLiteral("keywords"), QJsonArray::fromStringList(part.keywords)},
          {QStringLiteral("groups"), QJsonArray::fromStringList(groups + part.categories)},
          {QStringLiteral("supplier"), part.supplier},
          {QStringLiteral("part_number"), part.partNumber},
          {QStringLiteral("library"), part.library},
          {QStringLiteral("library_name"), part.libraryName},
          {QStringLiteral("designation"), part.designation},
          {QStringLiteral("sizes"), sizes},
          {QStringLiteral("other"), QJsonArray::fromStringList(other)}};
}

} // namespace

void PartGrid::matchSearch() {
  m_matches.clear();
  // The browser searches with library_search, whose answer has the tiers.
  if (m_externalSearch) {
    return;
  }
  QString corrected;
  const QString text = m_search->text().trimmed();
  if (!text.isEmpty() && !m_parts.isEmpty()) {
    if (m_matchItems.isEmpty()) {
      for (const PickerPart& listed : std::as_const(m_parts)) {
        m_matchItems.append(matchItem(listed));
      }
    }
    QJsonObject question = searchQuestion("library_match", text);
    question.insert(QStringLiteral("items"), m_matchItems);
    const QJsonObject answer = libraryCommand(question);
    m_matches = QList<Match>(m_parts.size());
    int place = 0;
    for (const QJsonValue& value : answer.value(QStringLiteral("found")).toArray()) {
      const QJsonObject found = value.toObject();
      const qsizetype at = found.value(QStringLiteral("at")).toInt(-1);
      if (at >= 0 && at < m_matches.size()) {
        m_matches[at] = {found.value(QStringLiteral("match")).toInt(), place++};
      }
    }
    corrected = str(answer.value(QStringLiteral("corrected")).toObject(), "text");
  }
  setCorrected(corrected);
}

PartGrid::Match PartGrid::matchOf(qsizetype i) const {
  if (m_externalSearch) {
    return {m_parts.at(i).match, 0};
  }
  return m_matches.isEmpty() ? Match{0, 0} : m_matches.value(i);
}

void PartGrid::setCorrected(const QString& words) {
  if (words == m_correctedTo) {
    return;
  }
  m_correctedTo = words;
  m_corrected->setText(words.isEmpty() ? QString() : correctedSearchText(words));
  m_corrected->setVisible(!words.isEmpty());
  if (!words.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Part picker search read as '%1'").arg(words);
  }
}

QList<bool> PartGrid::passing() const {
  QList<bool> out;
  out.reserve(m_parts.size());
  for (qsizetype i = 0; i < m_parts.size(); ++i) {
    out << (matchOf(i).tier >= 0 && passesFilters(m_parts.at(i)));
  }
  return out;
}

void PartGrid::flushSearch() { m_typing->flush(); }

bool PartGrid::passesFilters(const PickerPart& part) const {
  if (part.leftOut) {
    return false;
  }
  // The supplier (mitcad#949).
  if (!soldBy(part.suppliers, m_supplier->currentData().toString())) {
    return false;
  }
  // A part made for no system fits any (as library_build_candidates
  // says): a linear part's carriage beside its rail of a system; its mount
  // frames' systems count as its Build systems do (mitcad#3997).
  if (!systemChoiceShows(part.system, m_system->currentData().toString())) {
    return false;
  }
  return true;
}

void PartGrid::refill(bool notify) {
  hideHover();
  QList<PickerPart> kept;
  QList<int> tiers;
  QList<OrderedPart> order;
  QList<QStringList> groups;
  // The filters once for the tiles and the groups' counts (mitcad#3997).
  const QList<bool> filtered = passing();
  QList<qsizetype> candidates;
  QStringList systems;
  QList<QStringList> regions;
  // Hidden here by another filter than Units and Standards; and what All
  // components has for a group that lists nothing.
  int hiddenByOthers = 0;
  m_elsewhere = 0;
  m_hiddenElsewhere = 0;
  for (qsizetype i = 0; i < m_parts.size(); ++i) {
    if (matchOf(i).tier < 0) {
      continue;
    }
    const PickerPart& listed = m_parts.at(i);
    if (m_group != kAll) {
      const bool shownInAll = filtered.value(i) && unitsShow(m_unitsShown, listed.unitSystem) &&
                              standardsShow(m_standardsShown, listed.standardsRegions);
      ++(shownInAll ? m_elsewhere : m_hiddenElsewhere);
    }
    if (!inGroupOf(listed, m_group)) {
      continue;
    }
    if (filtered.value(i)) {
      candidates.append(i);
    } else {
      ++hiddenByOthers;
    }
  }
  // The best match first; those alike in the order given.
  std::stable_sort(candidates.begin(), candidates.end(), [this](qsizetype a, qsizetype b) {
    const Match first = matchOf(a);
    const Match second = matchOf(b);
    return first.tier != second.tier ? first.tier < second.tier : first.place < second.place;
  });
  for (const qsizetype i : std::as_const(candidates)) {
    systems.append(m_parts.at(i).unitSystem);
    regions.append(m_parts.at(i).standardsRegions);
  }
  const bool apply = choicesApply(m_group);
  const PartsListing listing = underFilters(systems, regions, apply ? m_unitsShown : UnitsShown::Both,
                                            apply ? m_standardsShown : StandardsShown::All);
  for (const int at : listing.shown) {
    const PickerPart& listed = m_parts.at(candidates.at(at));
    kept.append(listed);
    tiers.append(matchOf(candidates.at(at)).tier);
    // Its groups by key, and its categories' ids (stars kept before
    // mitcad#527).
    QStringList keys;
    for (const PartGroupPath& group : listed.groups) {
      keys << groupKey(group.names);
    }
    keys << listed.categories;
    order.append({listed.library, listed.component, keys.value(0), listed.config, listed.defaultRow});
    groups.append(keys);
  }
  // Starred first, then the rest, each in the given order; in Favourites
  // the starred groups' parts first. Under a search among those that match
  // it as well (all alike without one).
  QList<PickerPart> shown;
  for (qsizetype from = 0; from < kept.size();) {
    qsizetype to = from + 1;
    while (to < kept.size() && tiers.at(to) == tiers.at(from)) {
      ++to;
    }
    for (const int at : pickerOrder(order.mid(from, to - from), m_group == kFavourites, groups.mid(from, to - from))) {
      if (at >= 0 && from + at < to) {
        shown.append(kept.at(from + at));
      }
    }
    from = to;
  }
  const QString before = m_current;
  QHash<QString, int> uses;
  for (const PickerPart& tile : shown) {
    uses.insert(tile.key, countOf(tile));
  }
  m_filling = true;
  m_model->setShown(shown, uses);
  m_filling = false;
  showHidden(listing, hiddenByOthers);
  // The groups' counts under the search and the filters (mitcad#1015),
  // logged before the tiles.
  findUncounted();
  updateGroups(countGroups(filtered));
  qInfo().noquote() << QStringLiteral("Part picker group %1: %2 parts, first %3")
                           .arg(groupName(m_group))
                           .arg(shown.size())
                           .arg(shown.isEmpty() ? QStringLiteral("-") : tileLabel(shown.first()));
  logTiles(false);
  // No component to choose from at all, only None or nothing (mitcad#8172).
  const bool none = std::none_of(m_parts.cbegin(), m_parts.cend(),
                                 [](const PickerPart& part) { return !part.library.isEmpty(); });
  const QString nothing = none ? m_nothing : QString();
  const QString problem = none ? m_problem : QString();
  if (!shown.isEmpty() && nothing.isEmpty() && problem.isEmpty()) {
    clearEmpty();
  } else if (!m_externalSearch && m_partsSet) {
    EmptyFacts facts;
    facts.nothing = nothing;
    facts.problem = problem;
    facts.noLibrary = nothing.isEmpty() ? m_parts.isEmpty() && !anyLibraryFetched() : !anyLibraryRead();
    qInfo().noquote() << QStringLiteral("Part picker empty: %1").arg(logname::text(sayEmpty(facts).log));
  }
  if (m_model->rowOf(before) >= 0) {
    setCurrent(before, false);
  } else if (notify) {
    selectFirst(true);
  } else {
    setCurrent(QString(), false);
  }
  emit tilesChanged();
}

void PartGrid::refreshStars() {
  // Only the stars: the groups keep their order and their rows, the tiles
  // their places and the current one its selection (mitcad#517).
  // Favourites' count follows the star in its place (mitcad#1015).
  const QColor outline = palette().color(QPalette::PlaceholderText);
  const QHash<QString, int> counts = countGroups();
  for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
    const QString id = (*it)->data(0, Qt::UserRole).toString();
    showCount(*it, counts);
    if (!id.startsWith(QLatin1Char(':'))) {
      (*it)->setIcon(0, starIcon(groupStarred(id), outline));
#ifdef MITCAD_MAC_UI
      (*it)->setData(0, kGroupStarRole, groupStarred(id));
#endif
    }
  }
  m_model->refreshStars();
  logTiles(true);
  // By name, without the counts: the rows stay where they were.
  qInfo().noquote() << QStringLiteral("Part picker groups kept: %1").arg(groupsText(false));
  emit starsChanged();
}

QString PartGrid::groupsText(bool counts) const {
  QStringList names;
  for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
    const QTreeWidgetItem* item = *it;
    bool shown = true;
    for (const QTreeWidgetItem* up = item->parent(); up != nullptr; up = up->parent()) {
      shown = shown && up->isExpanded();
    }
    if (!shown) {
      continue;
    }
    QString name = groupName(item->data(0, Qt::UserRole).toString());
    if (counts) {
      const QString key = item->data(0, Qt::UserRole).toString();
      name += QStringLiteral(" (%1)").arg(m_uncounted.contains(key)
                                              ? QStringLiteral("...")
                                              : QString::number(item->data(0, kGroupCountRole).toInt()));
    }
    if (item->childCount() > 0 && !item->isExpanded()) {
      name += QStringLiteral(" (folded)");
    }
    names << name;
  }
  return names.join(QStringLiteral(", "));
}

void PartGrid::logTiles(bool kept) const {
  QStringList tiles;
  for (int row = 0; row < m_model->rowCount() && row < 24; ++row) {
    QString tile = tileLabel(*m_model->part(row));
    if (const QString level = m_model->part(row)->level; !level.isEmpty()) {
      tile += QStringLiteral(" [%1]").arg(level);
    }
    const int uses = m_model->index(row).data(PartGridModel::kCountRole).toInt();
    if (uses > 0) {
      tile += QStringLiteral(" x%1").arg(uses);
    }
    tiles << tile;
  }
  if (m_model->rowCount() > 24) {
    tiles << QStringLiteral("...");
  }
  if (kept) {
    const PickerPart* current = currentPart();
    qInfo().noquote() << QStringLiteral("Part picker tiles kept: %1; current %2")
                             .arg(tiles.join(QStringLiteral(", ")),
                                  current != nullptr ? tileLabel(*current) : QStringLiteral("none"));
  } else {
    qInfo().noquote() << QStringLiteral("Part picker tiles: %1").arg(tiles.join(QStringLiteral(", ")));
  }
}

void PartGrid::logPlaces(const std::function<QString(const QWidget*, const QPoint&)>& at) const {
  if (!uiPlacesLogged()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Part picker place search at %1").arg(at(m_search, m_search->rect().center()));
  // The star of the current tile.
  const QRect chosen = m_view->visualRect(m_model->index(m_model->rowOf(m_current)));
  if (!m_current.isEmpty() && m_view->viewport()->rect().contains(tileStarRect(chosen, m_tile))) {
    qDebug().noquote() << QStringLiteral("Part picker place star at %1")
                              .arg(at(m_view->viewport(), tileStarRect(chosen, m_tile).center()));
  }
  const QRect groups = m_groups->viewport()->rect();
  for (QTreeWidgetItemIterator it(m_groups); *it != nullptr; ++it) {
    const QTreeWidgetItem* item = *it;
    // The middle of the row: its star is at its left end. A row inside a
    // folded group has no place.
    const QRect box = m_groups->visualItemRect(item);
    if (item->isHidden() || box.isEmpty() || !groups.contains(box.center())) {
      continue;
    }
    const QString key = item->data(0, Qt::UserRole).toString();
    qDebug().noquote() << QStringLiteral("Part picker group row %1 at %2")
                              .arg(groupName(key), at(m_groups->viewport(), box.center()));
    // A library group's star, at the left end of its row (mitcad#517).
    if (!key.startsWith(QLatin1Char(':'))) {
      const QPoint star(box.left() + m_groups->iconSize().width() / 2 + 4, box.center().y());
      qDebug().noquote() << QStringLiteral("Part picker place group star %1 at %2")
                                .arg(groupName(key), at(m_groups->viewport(), star));
    }
    // The fold's arrow, left of the row (mitcad#527).
    if (item->childCount() > 0) {
      const QPoint fold(box.left() - m_groups->indentation() / 2, box.center().y());
      qDebug().noquote() << QStringLiteral("Part picker place group fold %1 at %2")
                                .arg(groupName(key), at(m_groups->viewport(), fold));
    }
  }
  const QRect sight = m_view->viewport()->rect();
  for (int row = 0; row < m_model->rowCount() && row < 24; ++row) {
    const PickerPart* shown = m_model->part(row);
    const QRect tile = m_view->visualRect(m_model->index(row));
    if (shown == nullptr || !sight.contains(tile.center())) {
      continue;
    }
    // The middle of the tile: its star is in a corner.
    qDebug().noquote() << QStringLiteral("Part picker tile %1 at %2").arg(tileLabel(*shown), at(m_view->viewport(), tile.center()));
  }
}

void PartGrid::step(int by) {
  const int count = m_model->rowCount();
  if (count == 0) {
    return;
  }
  const int row = m_model->rowOf(m_current);
  const int next = row < 0 ? 0 : std::clamp(row + by, 0, count - 1);
  if (next != row) {
    setCurrent(m_model->part(next)->key, true);
  }
}

void PartGrid::setTileSize(int size) {
  m_tile = std::clamp(size, kMinTile, kMaxTile);
  m_model->setTileSize(m_tile);
  m_view->setIconSize(QSize(m_tile, m_tile));
  m_view->setGridSize(tileBox(m_tile, m_view->fontMetrics()) + QSize(6, 6));
  if (m_empty != nullptr && m_empty->isVisible()) {
    placeEmpty();
  }
}

void PartGrid::showHover(const QModelIndex& index, const QPoint& global) {
  const PickerPart* shown = m_model->part(index.row());
  if (shown == nullptr) {
    hideHover();
    return;
  }
  // One not read yet comes to the hover as it is read (picturesRead).
  showHoverPicture(m_model->image(*shown));
  m_hoverText->setText(partDetails(*shown, countOf(*shown), true));
  m_hoverAt = global;
  placeHover();
  m_hover->show();
  m_hoverKey = shown->key;
  qDebug().noquote() << QStringLiteral("Part picker hover %1").arg(tileLabel(*shown));
}

void PartGrid::showHoverPicture(const QImage& picture) {
  if (picture.isNull()) {
    m_hoverImage->hide();
    return;
  }
  m_hoverImage->setPixmap(QPixmap::fromImage(
      picture.width() > kHoverImage || picture.height() > kHoverImage
          ? picture.scaled(kHoverImage, kHoverImage, Qt::KeepAspectRatio, Qt::SmoothTransformation)
          : picture));
  m_hoverImage->show();
}

void PartGrid::placeHover() {
  const QPoint global = m_hoverAt;
  m_hover->adjustSize();
  QPoint at = global + QPoint(16, 20);
  if (const QScreen* screen = QGuiApplication::screenAt(global)) {
    const QRect room = screen->availableGeometry();
    at.setX(std::min(at.x(), room.right() - m_hover->width()));
    if (at.y() + m_hover->height() > room.bottom()) {
      at.setY(global.y() - m_hover->height() - 8);
    }
    at.setX(std::max(at.x(), room.left()));
    at.setY(std::max(at.y(), room.top()));
  }
  m_hover->move(at);
}

void PartGrid::hideHover() {
  if (m_hover != nullptr && m_hover->isVisible()) {
    m_hover->hide();
  }
  m_hoverKey.clear();
}

void PartGrid::hideEvent(QHideEvent* event) {
  hideHover();
  QWidget::hideEvent(event);
}

bool PartGrid::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::KeyPress) {
    m_keyHeld = static_cast<QKeyEvent*>(event)->isAutoRepeat();
  } else if (event->type() == QEvent::MouseButtonPress) {
    m_keyHeld = false;
  }
  if (watched == m_search && event->type() == QEvent::KeyPress) {
    // Up and Down in the search move through the tiles.
    const int key = static_cast<QKeyEvent*>(event)->key();
    // The tiles of the text typed, not of the text before the pause.
    if (key == Qt::Key_Down || key == Qt::Key_Up || key == Qt::Key_Return || key == Qt::Key_Enter) {
      m_typing->flush();
    }
    if ((key == Qt::Key_Down || key == Qt::Key_Up) && m_model->rowCount() > 0) {
      step(key == Qt::Key_Down ? 1 : -1);
      return true;
    }
  } else if (watched == m_view && event->type() == QEvent::KeyPress) {
    const int key = static_cast<QKeyEvent*>(event)->key();
    if ((key == Qt::Key_Return || key == Qt::Key_Enter) && !m_current.isEmpty()) {
      emit activated(m_current);
      return true;
    }
  } else if (watched == m_view->viewport()) {
    switch (event->type()) {
    case QEvent::ToolTip: {
      const auto* help = static_cast<QHelpEvent*>(event);
      const QModelIndex index = m_view->indexAt(help->pos());
      if (index.isValid()) {
        showHover(index, help->globalPos());
      } else {
        hideHover();
      }
      return true;
    }
    case QEvent::MouseMove: {
      if (!m_hoverKey.isEmpty()) {
        const QModelIndex index = m_view->indexAt(static_cast<QMouseEvent*>(event)->position().toPoint());
        if (!index.isValid() || index.data(PartGridModel::kKeyRole).toString() != m_hoverKey) {
          hideHover();
        }
      }
      break;
    }
    case QEvent::Leave:
    case QEvent::Wheel:
      hideHover();
      break;
    case QEvent::MouseButtonPress:
      m_starHit = false;
      hideHover();
      break;
    case QEvent::MouseButtonRelease: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      const QPoint at = mouse->position().toPoint();
      const QModelIndex index = m_view->indexAt(at);
      if (mouse->button() == Qt::LeftButton && index.isValid() &&
          tileStarRect(m_view->visualRect(index), m_tile).contains(at)) {
        // The star, not the tile: toggled once the view is done with the
        // click (the tiles are made again).
        m_starHit = true;
        const QString key = index.data(PartGridModel::kKeyRole).toString();
        QTimer::singleShot(0, this, [this, key] { star(key); });
      }
      break;
    }
    default:
      break;
    }
  } else if (watched == m_groups->viewport() && event->type() == QEvent::MouseButtonRelease) {
    const auto* mouse = static_cast<QMouseEvent*>(event);
    const QPoint at = mouse->position().toPoint();
    if (QTreeWidgetItem* item = m_groups->itemAt(at)) {
      // The star at the row's left end; left of the row is the fold's arrow.
      const QRect box = m_groups->visualItemRect(item);
      if (mouse->button() == Qt::LeftButton && at.x() >= box.left() &&
          at.x() < box.left() + m_groups->iconSize().width() + 8) {
        const QString group = item->data(0, Qt::UserRole).toString();
        QTimer::singleShot(0, this, [this, group] { starGroup(group); });
      }
    }
  }
  return QWidget::eventFilter(watched, event);
}

// ---------------------------------------------------------------------------
// PartPicker

PartPicker* PartPicker::of(QWidget* window) {
  // The main window itself, also inside a document frame (mitcad#1172),
  // whose top-level window holds several documents, each with its own
  // design (In this design) and so its own picker.
  QWidget* top = window != nullptr ? window->window() : nullptr;
  for (QWidget* parent = window; parent != nullptr; parent = parent->parentWidget()) {
    if (qobject_cast<QMainWindow*>(parent) != nullptr) {
      top = parent;
      break;
    }
  }
  if (top != nullptr) {
    if (auto* found = top->findChild<PartPicker*>(QString(), Qt::FindDirectChildrenOnly)) {
      return found;
    }
  }
  return new PartPicker(top);
}

PartPicker::PartPicker(QWidget* parent) : QDialog(parent) {
  setObjectName(QStringLiteral("partPicker"));
  markDesignWindow(this, QStringLiteral("component picker")); // goes with its design's tab (mitcad#6691)
  setWindowTitle(tr("Component Picker"));
  setModal(false);
  // The view keeps the keyboard: the picker is there to be clicked.
  setAttribute(Qt::WA_ShowWithoutActivating);
  // The same in the native frontend: an AppKit utility panel that does not
  // take the keyboard from the document, its frame kept under this key
  // (showDialog, mitcad#819).
  setProperty("nativeUtilityWindow", true);
  setProperty("nativeFrameKey", QStringLiteral("partPicker/nativeFrame"));
  resize(780, 560);
  auto* layout = new QVBoxLayout(this);
  m_grid = new PartGrid;
  layout->addWidget(m_grid, 1);
  // An open table's options (mitcad#810), under the grid.
  m_options = new OptionChooser;
  m_options->setObjectName(QStringLiteral("partPickerOptions"));
  m_options->setLogName(QStringLiteral("Part picker"));
  m_options->hide();
  layout->addWidget(m_options);
  auto* buttons = new QDialogButtonBox;
  m_pin = new QToolButton;
  m_pin->setObjectName(QStringLiteral("partPickerPin"));
  m_pin->setText(tr("&Pin"));
  m_pin->setCheckable(true);
  m_pin->setToolTip(tr("Keep the picker open when the command ends; it follows the next command that chooses components"));
  mac::styleIconToggle(m_pin, QStringLiteral("pin"), QStringLiteral("pin.fill"));
  auto* close = new QPushButton(tr("Close"));
  auto* footer = new QHBoxLayout;
  footer->addWidget(m_pin);
  footer->addStretch(1);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, close);
  footer->addWidget(buttons);
  layout->addLayout(footer);
  mac::styleDialog(this);
  m_saveTimer.setSingleShot(true);
  m_saveTimer.setInterval(400);
  connect(&m_saveTimer, &QTimer::timeout, this, [this] {
    if (m_restored && !testAttribute(Qt::WA_DontShowOnScreen)) {
      QSettings().setValue(kGeometryKey, saveGeometry());
    }
  });
  connect(close, &QPushButton::clicked, this, &QWidget::hide);
  connect(m_pin, &QToolButton::toggled, this, [](bool on) {
    qInfo().noquote() << QStringLiteral("Part picker pinned %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  connect(m_grid, &PartGrid::clicked, this, &PartPicker::choose);
  connect(m_grid, &PartGrid::activated, this, &PartPicker::choose);
  connect(m_grid, &PartGrid::currentChanged, this, [this](const QString& key) {
    if (key != m_optionsFor) {
      // The tile chosen keeps the options it was chosen with.
      showOptions(key, key == m_chosenTile ? build::keyOptions(m_request.current) : QJsonObject());
    }
  });
  // An option changed: the part chosen with the options follows them.
  connect(m_options, &OptionChooser::optionsChanged, this, [this] {
    if (!m_showingOptions && !m_chosenTile.isEmpty() && m_chosenTile == m_optionsFor) {
      choose(m_chosenTile);
    }
  });
  m_placesTimer.setSingleShot(true);
  m_placesTimer.setInterval(150);
  connect(&m_placesTimer, &QTimer::timeout, this, [this] { logPlaces(); });
  TestSync::watch(&m_placesTimer);
  // The window moved or was resized (mitcad#528): its places again once it
  // settles, when they are not where they were logged last; the UI tests'
  // sync waits for it.
  m_movedTimer.setSingleShot(true);
  m_movedTimer.setInterval(50);
  connect(&m_movedTimer, &QTimer::timeout, this, [this] {
    if (isVisible() && m_loggedGeometry.isValid() && placesGeometry() != m_loggedGeometry) {
      logPlaces();
    }
  });
  TestSync::watch(&m_movedTimer);
  connect(m_grid, &PartGrid::tilesChanged, this, &PartPicker::logPlacesLater);
  connect(m_grid, &PartGrid::placesChanged, this, &PartPicker::logPlacesLater);
  connect(m_grid, &PartGrid::currentChanged, this, &PartPicker::logPlacesLater); // its star's
  // No library on this computer: its Update gets the enabled sources.
  connect(m_grid, &PartGrid::emptyPressed, this, [this](EmptyAction action) {
    if (action == EmptyAction::Update) {
      fetchLibraries(this, LibrarySettings::load().enabledUrls());
      emit LibraryAutoUpdate::instance().updated(); // lists them (refreshParts)
    }
  });
}

QRect PartPicker::placesGeometry() const {
  // Where the window is in the main window (its places are logged there).
  const QWidget* host = parentWidget() != nullptr ? parentWidget()->window() : nullptr;
  const QPoint corner = mapToGlobal(QPoint(0, 0));
  return QRect(host != nullptr ? host->mapFromGlobal(corner) : corner, size());
}

void PartPicker::logPlacesLater() {
  if (isVisible()) {
    m_placesTimer.start();
  }
}

void PartPicker::logPlaces() const {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  // As the panel's places (GlassCard::mapToHost): in the main window.
  const QWidget* host = parentWidget() != nullptr ? parentWidget()->window() : nullptr;
  const auto at = [this, host](const QWidget* widget, const QPoint& point) {
    const QPoint global = widget->mapToGlobal(point);
    const QPoint inHost = host != nullptr ? host->mapFromGlobal(global) : global;
    const QPoint own = mapFromGlobal(global);
    return QStringLiteral("%1,%2; in the picker %3,%4").arg(inHost.x()).arg(inHost.y()).arg(own.x()).arg(own.y());
  };
  qDebug().noquote() << QStringLiteral("Part picker place pin at %1").arg(at(m_pin, m_pin->rect().center()));
  m_grid->logPlaces(at);
  m_loggedGeometry = placesGeometry();
}

PartPicker::~PartPicker() {
  m_placesTimer.stop();
  m_movedTimer.stop();
  m_saveTimer.stop();
  if (m_restored && isVisible() && !testAttribute(Qt::WA_DontShowOnScreen)) {
    QSettings().setValue(kGeometryKey, saveGeometry());
  }
}

void PartPicker::ask(const PickerRequest& request) {
  const bool following = isVisible() && isPinned() && request.command != m_request.command;
  const bool another = request.command != m_request.command || request.input != m_request.input;
  m_request = request;
  setWindowTitle(request.title.isEmpty() ? tr("Component Picker") : tr("Component Picker - %1").arg(request.title));
  if (m_designStale) {
    readDesign();
  }
  m_grid->setNothing(request.nothing, request.problem);
  if (another) {
    m_grid->setOtherParts(request.parts);
  } else {
    m_grid->setParts(request.parts);
  }
  m_grid->setSystem(request.system);
  // The part chosen in sight, highlighted (mitcad#452); with its options
  // (mitcad#810).
  m_chosenTile = tileOf(request.current);
  showOptions(m_chosenTile, build::keyOptions(request.current));
  if (m_grid->reveal(m_chosenTile)) {
    if (const PickerPart* current = m_grid->currentPart()) {
      qInfo().noquote() << QStringLiteral("Part picker shows the part chosen: %1").arg(tileLabel(*current));
    }
  }
  qInfo().noquote() << (following ? QStringLiteral("Part picker follows %2: %1 parts")
                                  : QStringLiteral("Part picker opened: %1 parts for %2"))
                           .arg(request.parts.size())
                           .arg(request.command);
  if (!m_restored) {
    restoreGeometry(QSettings().value(kGeometryKey).toByteArray());
    m_restored = true;
  }
  // Shown through the shared dispatch (mitcad#819): Qt shows its window
  // once; the native frontend hosts the picker in an AppKit utility panel
  // and brings that panel forward again while it is open, without taking
  // the keyboard. A native panel's presenter is never on the screen.
  showDialog(this);
  if (!testAttribute(Qt::WA_DontShowOnScreen)) {
    raise();
  }
  logPlacesLater();
}

void PartPicker::setParts(const QList<PickerPart>& parts, const QString& current) {
  m_request.parts = parts;
  m_grid->setParts(parts);
  if (!current.isEmpty()) {
    m_grid->setCurrent(current);
  }
}

void PartPicker::setNothing(const QString& nothing, const QString& problem) {
  m_request.nothing = nothing;
  m_request.problem = problem;
  m_grid->setNothing(nothing, problem);
}

void PartPicker::refreshParts(const QList<PickerPart>& parts) {
  setParts(parts, m_request.current);
  qInfo().noquote() << QStringLiteral("Part picker refreshed: %1 parts for %2")
                           .arg(parts.size())
                           .arg(m_request.command);
}

void PartPicker::setCurrent(const QString& key) {
  m_request.current = key;
  const QString tile = tileOf(key);
  m_grid->setCurrent(tile);
  if (tile != m_optionsFor) {
    showOptions(tile, build::keyOptions(key));
  }
}

QString PartPicker::tileOf(const QString& key) const {
  if (!key.contains(QLatin1Char('?'))) {
    return key;
  }
  const QString base = build::baseKey(key);
  const QString prefix = build::keyPrefix(base);
  QString found;
  for (const PickerPart& listed : m_grid->allParts()) {
    if (listed.key == base) {
      return listed.key;
    }
    if (found.isEmpty() && build::keyPrefix(listed.key) == prefix) {
      found = listed.key;
    }
  }
  return found;
}

void PartPicker::showOptions(const QString& key, const QJsonObject& parameters) {
  const PickerPart* shown = nullptr;
  for (const PickerPart& listed : m_grid->allParts()) {
    if (listed.key == key) {
      shown = &listed;
      break;
    }
  }
  m_optionsFor = key;
  // A BUILD part's length is BUILD's (mitcad#1950): a part whose only
  // option it is has no options here.
  const QStringList hidden =
      shown == nullptr || shown->lengthParameter.isEmpty() ? QStringList() : QStringList{shown->lengthParameter};
  if (shown == nullptr || !isOpenTable(shown->table, hidden) || !shown->refused.isEmpty()) {
    m_options->hide();
    return;
  }
  m_showingOptions = true;
  m_options->setHiddenOptions(hidden);
  m_options->setOptionsQuery(libraryOptionsQuery(libraryCommand, shown->url, shown->library, shown->rev,
                                                 shown->component, [this] { return m_options->standard(); }));
  // The Standard and Supplier filters above the options (mitcad#949): the
  // grid's supplier to start with.
  m_options->setSupplierFilter(m_grid->supplierFilter(), false);
  m_options->setTable(shown->table, shown->config, parameters);
  m_showingOptions = false;
  m_options->setVisible(m_options->isOpen());
  qInfo().noquote() << QStringLiteral("Part picker options of %1: %2").arg(tileLabel(*shown), m_options->summary());
}

void PartPicker::commandEnded(const QString& ended) {
  if (!ended.isEmpty() && ended != m_request.command) {
    return;
  }
  if (isPinned()) {
    if (isVisible()) {
      qInfo().noquote() << QStringLiteral("Part picker stays pinned after %1").arg(ended);
    }
    return;
  }
  if (isVisible() || hiddenWithDesign(this)) {
    qInfo().noquote() << QStringLiteral("Part picker closed with %1").arg(ended);
    closeDesignWindow(this);
  }
}

void PartPicker::inputHidden(const QString& command, const QString& input) {
  if (command != m_request.command || input != m_request.input || (!isVisible() && !hiddenWithDesign(this))) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Part picker closed: %1 hides %2").arg(command, input);
  closeDesignWindow(this);
}

bool PartPicker::isPinned() const { return m_pin->isChecked(); }

void PartPicker::setPinned(bool on) { m_pin->setChecked(on); }

void PartPicker::setDesignParts(std::function<QList<UsedPart>()> read) {
  m_readDesign = std::move(read);
  m_designStale = true;
  if (isVisible()) {
    readDesign();
  }
}

void PartPicker::designChanged() {
  if (isVisible()) {
    readDesign();
  } else {
    m_designStale = true;
  }
}

void PartPicker::readDesign() {
  m_designStale = false;
  if (!m_readDesign) {
    return;
  }
  try {
    m_grid->setUsedParts(m_readDesign());
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Part picker: the design's parts not read: %1")
                                .arg(logname::text(mitcad::modelMessage(error.what())));
  }
}

void PartPicker::choose(const QString& key) {
  for (const PickerPart& listed : m_grid->allParts()) {
    if (listed.key != key) {
      continue;
    }
    if (!listed.refused.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Part picker refused %1: %2")
                               .arg(partLabel(listed), logname::text(listed.refused));
      return;
    }
    // A part of an open table: with the options under the grid (mitcad#810),
    // a BUILD part's length left to BUILD (mitcad#1950).
    const QStringList hidden =
        listed.lengthParameter.isEmpty() ? QStringList() : QStringList{listed.lengthParameter};
    if (isOpenTable(listed.table, hidden) && m_optionsFor != key) {
      showOptions(key);
    }
    m_chosenTile = key;
    // (Hidden: the part has no options here, whatever the last table was.)
    if (m_optionsFor == key && m_options->isOpen() && !m_options->isHidden()) {
      PickerPart withOptions = listed;
      withOptions.config = m_options->row();
      withOptions.key = build::optionsKey(key, withOptions.config, m_options->parameters());
      m_request.current = withOptions.key;
      qInfo().noquote() << QStringLiteral("Part picker chose %1 with options %2")
                               .arg(partLabel(listed), m_options->summary());
      emit chosen(withOptions, m_request.command);
      return;
    }
    m_request.current = key;
    qInfo().noquote() << QStringLiteral("Part picker chose %1%2")
                             .arg(partLabel(listed), listed.config.isEmpty()
                                                         ? QString()
                                                         : QStringLiteral(" (%1)").arg(listed.config));
    emit chosen(listed, m_request.command);
    return;
  }
}

// A natively hosted picker's presenter is off the screen: its AppKit panel
// keeps its own frame (nativeFrameKey), so the Qt geometry is left as it was.
void PartPicker::saveGeometryLater() {
  if (m_restored && isVisible() && !testAttribute(Qt::WA_DontShowOnScreen)) {
    m_saveTimer.start();
  }
}

void PartPicker::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  if (m_designStale) {
    readDesign();
  }
  logPlacesLater();
}

void PartPicker::hideEvent(QHideEvent* event) {
  if (m_restored && !testAttribute(Qt::WA_DontShowOnScreen)) {
    m_saveTimer.stop();
    QSettings().setValue(kGeometryKey, saveGeometry());
  }
  m_designStale = true;
  QDialog::hideEvent(event);
}

void PartPicker::moveEvent(QMoveEvent* event) {
  QDialog::moveEvent(event);
  saveGeometryLater();
  if (isVisible()) {
    m_movedTimer.start(); // mitcad#528
  }
}

void PartPicker::resizeEvent(QResizeEvent* event) {
  QDialog::resizeEvent(event);
  saveGeometryLater();
  // A new size lays the tiles out again: its size differs from the one
  // logged, so the check logs every place anew (mitcad#528).
  if (isVisible()) {
    m_movedTimer.start();
  }
}

} // namespace mitcad
