// SPDX-License-Identifier: MIT
#include "StartGroups.hpp"

#include <algorithm>
#include <optional>
#include <utility>

#include <QAbstractButton>
#include <QApplication>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QEvent>
#include <QFont>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPushButton>
#include <QRegion>
#include <QSettings>
#include <QTimer>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../cloud/CloudDialogs.hpp"
#include "../cloud/CloudSpaces.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/KeptCallback.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace start {
QString foldedKey() { return QStringLiteral("start/foldedGroups"); }
QString openKey() { return QStringLiteral("start/openFolders"); }
} // namespace start

namespace {

constexpr int kRowHeight = 32;
constexpr int kHeaderHeight = 26;
constexpr int kGlyph = 18;
constexpr int kArrow = 14;
// One step a level, as every tree's (UI conventions, Lists and trees).
constexpr int kIndent = panel::kTreeIndentation;

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad", text); }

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

QString plain(const QString& text) {
  QString name = text;
  name.remove(QChar(0x2026));
  name.remove(QLatin1Char('&'));
  return name.trimmed();
}

// The fold arrow: down when open, right when folded.
void paintArrow(QPainter* painter, const QRectF& box, bool open, const QColor& color) {
  QPainterPath path;
  const double s = box.width() / 24.0;
  const QPointF o = box.topLeft();
  if (open) {
    path.moveTo(o + QPointF(7 * s, 9.5 * s));
    path.lineTo(o + QPointF(12 * s, 14.5 * s));
    path.lineTo(o + QPointF(17 * s, 9.5 * s));
  } else {
    path.moveTo(o + QPointF(9.5 * s, 7 * s));
    path.lineTo(o + QPointF(14.5 * s, 12 * s));
    path.lineTo(o + QPointF(9.5 * s, 17 * s));
  }
  QPen pen(color, 1.8 * s * 1.3);
  pen.setCapStyle(Qt::RoundCap);
  pen.setJoinStyle(Qt::RoundJoin);
  painter->setPen(pen);
  painter->setBrush(Qt::NoBrush);
  painter->drawPath(path);
}

// A row of the groups: a header (its fold arrow, its title in the section
// headings' style, the usage or the count at its right), a project or
// folder (the indentation of its depth, a fold arrow for a folder, its
// icon, its name, its marks at the right) or an add row. The row shown is
// in the accent's tint, a drop target outlined in the drop color.
class GroupRow : public QAbstractButton {
public:
  enum class Look { Header, Row, Add };

  GroupRow(Look look, int depth, const QString& icon, const QString& text, QWidget* parent = nullptr)
      : QAbstractButton(parent), m_look(look), m_depth(depth), m_icon(icon) {
    setText(text);
    setAccessibleName(text);
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  // Kept while its menu is open: the rows can be made again meanwhile.
  KeptCallback<void(const QPoint& global)> menu;
  // The drag's steps (StartGroups): true when the event was the drag's.
  std::function<bool(QMouseEvent*)> pressed;
  std::function<bool(QMouseEvent*)> moved;
  std::function<bool(QMouseEvent*)> released;
  // A click on the trailing marks (a git project's ↓2 ↑1): its Sync Now.
  std::function<void()> trailingClicked;
  Qt::KeyboardModifiers modifiers; // of the click that chose it

  void setIconName(const QString& icon) {
    m_icon = icon;
    update();
  }
  void setArrow(bool open) {
    m_arrow = true;
    m_open = open;
    update();
  }
  void setTrailing(const QString& text, bool warning) {
    m_trailing = text;
    m_warning = warning;
    update();
  }
  void setDropTarget(bool on) {
    if (on != m_drop) {
      m_drop = on;
      update();
    }
  }

  QSize sizeHint() const override { return QSize(200, m_look == Look::Header ? kHeaderHeight : kRowHeight); }
  QSize minimumSizeHint() const override { return QSize(100, m_look == Look::Header ? kHeaderHeight : kRowHeight); }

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

  // The row shown is set by the page (setShown), never by the click.
  void nextCheckState() override {}

  void mousePressEvent(QMouseEvent* event) override {
    modifiers = event->modifiers();
    if (event->button() == Qt::RightButton) {
      // The menu comes with the system's context menu event; a right
      // click that brings none (posted input) opens it on release.
      m_menuShown = false;
      event->accept();
      return;
    }
    if (pressed && pressed(event)) {
      event->accept();
      return;
    }
    QAbstractButton::mousePressEvent(event);
  }
  void mouseMoveEvent(QMouseEvent* event) override {
    if (moved && moved(event)) {
      event->accept();
      return;
    }
    QAbstractButton::mouseMoveEvent(event);
  }
  void mouseReleaseEvent(QMouseEvent* event) override {
    modifiers = event->modifiers();
    if (event->button() == Qt::RightButton) {
      event->accept();
      const QPoint global = event->globalPosition().toPoint();
      TestSync::singleShot(0, this, [this, global] {
        if (!m_menuShown && menu) {
          m_menuShown = true;
          menu(global);
        }
      });
      return;
    }
    if (released && released(event)) {
      setDown(false);
      event->accept();
      emit QAbstractButton::released(); // as Qt's own release says it (HeldRows)
      return;
    }
    if (event->button() == Qt::LeftButton && trailingClicked && trailingRect().contains(event->position().toPoint())) {
      setDown(false);
      event->accept();
      emit QAbstractButton::released();
      trailingClicked();
      return;
    }
    QAbstractButton::mouseReleaseEvent(event);
  }
  void contextMenuEvent(QContextMenuEvent* event) override {
    event->accept();
    m_menuShown = true;
    if (menu) {
      menu(event->globalPos());
    }
  }

  // Where the trailing text is drawn, with a margin for the pointer.
  QRect trailingRect() const {
    if (m_trailing.isEmpty()) {
      return {};
    }
    const QFont small = scaledFont(this, m_look == Look::Header ? 0.85 : 0.92, false);
    const int across = QFontMetrics(small).horizontalAdvance(m_trailing);
    return QRect(width() - 8 - across - 6, 0, across + 14, height());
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
    if (m_drop) {
      painter.setPen(QPen(roleColor(ColorRole::DropAllowed, this), 2));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(box.adjusted(1, 1, -1, -1), kControlRadius, kControlRadius);
    } else if (hasFocus()) {
      painter.setPen(QPen(accentColor(palette()), 1));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(box, kControlRadius, kControlRadius);
    }
    const QColor dim = roleColor(ColorRole::TextSecondary, this);
    int left = 2 + m_depth * kIndent;
    // The trailing text (marks, usage, a count) at the right.
    const QFont small = scaledFont(this, m_look == Look::Header ? 0.85 : 0.92, false);
    const QFontMetrics smallMetrics(small);
    int right = width() - 8;
    if (!m_trailing.isEmpty()) {
      const int across = smallMetrics.horizontalAdvance(m_trailing);
      painter.setFont(small);
      painter.setPen(m_warning ? roleColor(ColorRole::WarningText, this) : dim);
      painter.drawText(QRect(right - across, 0, across, height()), Qt::AlignRight | Qt::AlignVCenter, m_trailing);
      right -= across + 6;
      if (m_warning) {
        // The warning's icon with its color: never the color alone.
        const int glyph = 14;
        themeIcon(QStringLiteral("warning")).paint(&painter, QRect(right - glyph, (height() - glyph) / 2, glyph, glyph));
        right -= glyph + 4;
      }
    }
    if (m_look == Look::Header) {
      paintArrow(&painter, QRectF(left, (height() - kArrow) / 2.0, kArrow, kArrow), m_open, dim);
      left += 16 + 2;
      // A section heading in sentence case (UI conventions, Text style).
      const QFont title = scaledFont(this, 0.85, true);
      painter.setFont(title);
      painter.setPen(dim);
      painter.drawText(QRect(left, 0, std::max(10, right - left), height()), Qt::AlignLeft | Qt::AlignVCenter,
                       QFontMetrics(title).elidedText(text(), Qt::ElideRight, std::max(10, right - left)));
      return;
    }
    if (m_arrow) {
      paintArrow(&painter, QRectF(left + 1, (height() - kArrow) / 2.0, kArrow, kArrow), m_open, dim);
    }
    left += 16 + 4;
    const QRect iconBox(left, (height() - kGlyph) / 2, kGlyph, kGlyph);
    themeIcon(m_icon).paint(&painter, iconBox, Qt::AlignCenter, isEnabled() ? QIcon::Normal : QIcon::Disabled);
    left = iconBox.right() + 10;
    const QFont rowFont = scaledFont(this, 1.0, isChecked() && m_look == Look::Row);
    painter.setFont(rowFont);
    painter.setPen(roleColor(ColorRole::Text, this));
    const int room = std::max(10, right - left);
    painter.drawText(QRect(left, 0, room, height()), Qt::AlignLeft | Qt::AlignVCenter,
                     QFontMetrics(rowFont).elidedText(text(), Qt::ElideMiddle, room));
  }

private:
  Look m_look;
  int m_depth;
  QString m_icon;
  QString m_trailing;
  bool m_warning = false;
  bool m_arrow = false;
  bool m_open = false;
  bool m_drop = false;
  bool m_menuShown = true;
};

// The name typed in place: Enter keeps it, Escape gives up; the window's
// single-key shortcuts never take its keys.
class NameField : public QLineEdit {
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
    if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
      event->accept();
      if (enter) {
        enter();
      }
      return;
    }
    if (event->key() == Qt::Key_Escape) {
      event->accept();
      if (escape) {
        escape();
      }
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
};

// The dialog's buttons and rows logged with their places, as the cloud
// dialogs log theirs ("Move to Folder Move at x,y", "Move to Folder row
// Workshop at x,y").
void logDialogPlaces(QDialog* dialog, const QString& prefix, QTreeWidget* tree) {
  if (!uiPlacesLogged()) {
    return;
  }
  TestSync::singleShot(80, dialog, [dialog, prefix, tree] {
    if (!dialog->isVisible()) {
      return;
    }
    QWidget* main = dialog->parentWidget() != nullptr ? dialog->parentWidget()->window() : dialog;
    for (const QAbstractButton* button : dialog->findChildren<QAbstractButton*>()) {
      if (button->isVisible() && !button->text().isEmpty()) {
        const QPoint at = main->mapFromGlobal(button->mapToGlobal(button->rect().center()));
        qDebug().noquote() << QStringLiteral("%1 %2 at %3,%4").arg(prefix, plain(button->text())).arg(at.x()).arg(at.y());
      }
    }
    if (tree == nullptr) {
      return;
    }
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      const QRect rect = tree->visualItemRect(*it);
      if (rect.isValid() && tree->viewport()->rect().intersects(rect)) {
        const QPoint at = main->mapFromGlobal(tree->viewport()->mapToGlobal(rect.center()));
        qDebug().noquote() << QStringLiteral("%1 row %2 at %3,%4")
                                  .arg(prefix, (*it)->data(0, Qt::UserRole + 1).toString())
                                  .arg(at.x())
                                  .arg(at.y());
      }
    }
  });
}

// A free name for a new folder in `parentId`: "New folder", "New folder 2".
QString freeFolderName(const CloudSpaces* cloud, const QString& parentId) {
  QStringList taken;
  for (const spaces::Item& item : cloud->items()) {
    if (item.parentId == parentId) {
      taken << item.name;
    }
  }
  const QString base = tr("New folder");
  QString name = base;
  for (int n = 2; taken.contains(name, Qt::CaseInsensitive) && n < 1000; ++n) {
    name = QStringLiteral("%1 %2").arg(base).arg(n);
  }
  return name;
}

} // namespace

StartGroups::StartGroups(Host host, QWidget* parent)
    : QWidget(parent), m_host(std::move(host)), m_held(this, [this] { rebuild(); }) {
  setObjectName(QStringLiteral("startPageGroups"));
  m_layout = new QVBoxLayout(this);
  m_layout->setContentsMargins(0, 0, 0, 0);
  m_layout->setSpacing(2);
  const QSettings settings;
  for (const QString& key : settings.value(start::foldedKey()).toStringList()) {
    m_folded.insert(key);
  }
  for (const QString& id : settings.value(start::openKey()).toStringList()) {
    m_open.insert(id);
  }
}

CloudSpaces* StartGroups::spaces() const { return m_host.spaces ? m_host.spaces() : nullptr; }

void StartGroups::saveState() const {
  QStringList folded(m_folded.cbegin(), m_folded.cend());
  QStringList open(m_open.cbegin(), m_open.cend());
  folded.sort();
  open.sort();
  QSettings settings;
  settings.setValue(start::foldedKey(), folded);
  settings.setValue(start::openKey(), open);
}

void StartGroups::setProjects(const QVector<ProjectRow>& projects, bool read) {
  m_projects = projects;
  m_projectsRead = read;
  rebuild();
}

void StartGroups::setShown(const QString& root, const QString& cloudId) {
  m_shownRoot = root;
  m_shownCloud = cloudId;
  for (auto it = m_info.cbegin(); it != m_info.cend(); ++it) {
    auto* row = const_cast<QAbstractButton*>(it.key());
    const RowInfo& info = it.value();
    bool on = false;
    if (info.kind == RowInfo::Kind::Local) {
      on = !root.isEmpty() && sameRoot(info.root, root);
    } else if (info.kind == RowInfo::Kind::Project) {
      on = (!root.isEmpty() && !info.root.isEmpty() && sameRoot(info.root, root)) ||
           (!cloudId.isEmpty() && info.id == cloudId) || m_selected.contains(info.id);
    } else if (info.kind == RowInfo::Kind::Folder) {
      on = m_selected.contains(info.id);
    }
    row->setChecked(on);
  }
}

const ProjectRow* StartGroups::workingCopy(const QString& projectId) const {
  if (projectId.isEmpty()) {
    return nullptr;
  }
  for (const ProjectRow& row : m_projects) {
    if (row.kind == ProjectRow::Kind::MitCadCloud && row.cloudProjectId == projectId) {
      return &row;
    }
  }
  return nullptr;
}

bool StartGroups::inCloudGroup(const ProjectRow& row) const {
  if (row.kind != ProjectRow::Kind::MitCadCloud || row.cloudSpaceId.isEmpty()) {
    return false;
  }
  for (const spaces::Group& group : m_groups) {
    if (group.cloud() && group.spaceId == row.cloudSpaceId) {
      return true;
    }
  }
  return false;
}

const spaces::Group* StartGroups::groupOf(const QString& key) const {
  for (const spaces::Group& group : m_groups) {
    if (group.key == key) {
      return &group;
    }
  }
  return nullptr;
}

void StartGroups::logged(const QString& line, QString* last) {
  if (line != *last && isVisible()) {
    *last = line;
    qInfo().noquote() << line;
  }
}

void StartGroups::forgetLogged() {
  m_loggedGroups.clear();
  m_loggedGroup.clear();
}

void StartGroups::clearRows() {
  for (const QPointer<QWidget>& widget : std::as_const(m_rows)) {
    if (widget) {
      widget->hide();
      m_layout->removeWidget(widget);
      widget->deleteLater();
    }
  }
  m_rows.clear();
  m_info.clear();
  m_editField = nullptr;
  m_dropTarget = nullptr;
}

QAbstractButton* StartGroups::addRow(const RowInfo& info) {
  GroupRow::Look look = info.kind == RowInfo::Kind::Header ? GroupRow::Look::Header
                        : info.kind == RowInfo::Kind::Add  ? GroupRow::Look::Add
                                                           : GroupRow::Look::Row;
  auto* row = new GroupRow(look, info.depth, QString(), info.name);
  row->setCheckable(info.kind != RowInfo::Kind::Header && info.kind != RowInfo::Kind::Add);
  connect(row, &QAbstractButton::clicked, this, [this, row] { rowClicked(row); });
  m_held.watch(row);
  row->menu = [this, row](const QPoint& global) { rowMenu(row, global); };
  if (info.kind == RowInfo::Kind::Folder || info.kind == RowInfo::Kind::Project) {
    row->pressed = [this, row](QMouseEvent* event) {
      if (event->button() == Qt::LeftButton) {
        m_pressed = row;
        m_pressAt = event->globalPosition().toPoint();
        m_dragging = false;
      }
      return false;
    };
    row->moved = [this, row](QMouseEvent* event) {
      if (m_pressed != row || !(event->buttons() & Qt::LeftButton)) {
        return false;
      }
      dragMoved(row, event->globalPosition().toPoint());
      return m_dragging;
    };
    row->released = [this, row](QMouseEvent* event) {
      if (m_pressed != row) {
        return false;
      }
      const bool dragged = m_dragging;
      if (dragged) {
        dragEnded(row, event->globalPosition().toPoint());
      }
      m_pressed = nullptr;
      m_dragging = false;
      return dragged;
    };
  }
  m_layout->addWidget(row);
  m_rows << row;
  m_info.insert(row, info);
  new PlaceWatcher(row, [this] {
    if (m_host.placesChanged) {
      m_host.placesChanged();
    }
  });
  return row;
}

void StartGroups::addNote(const QString& text, int depth, bool problem) {
  auto* note = new QLabel(text);
  note->setObjectName(QStringLiteral("startPageGroupNote"));
  note->setWordWrap(true);
  note->setContentsMargins(10 + depth * kIndent, 2, 4, 2);
  setRoleStyleSheet(note, problem ? ColorRole::ErrorText : ColorRole::TextSecondary);
  m_layout->addWidget(note);
  m_rows << note;
}

void StartGroups::addCloudHeading() {
  // A section's caption, not a row: it takes no click (mitcad#2978).
  auto* heading = new QLabel(tr("MitCad Cloud"));
  heading->setObjectName(QStringLiteral("startPageCloudHeading"));
  heading->setFont(scaledFont(heading, 0.85, true));
  heading->setContentsMargins(10, 12, 4, 2);
  heading->setToolTip(tr("Your projects in MitCad Cloud and the community's publications"));
  setRoleStyleSheet(heading, ColorRole::TextSecondary);
  m_layout->addWidget(heading);
  m_rows << heading;
  m_heading = heading;
}

void StartGroups::setCloudHeading(bool shown) {
  if (shown == m_cloudHeading) {
    return;
  }
  m_cloudHeading = shown;
  rebuild();
}

void StartGroups::addNameField(const spaces::Group& group, const QString& parentId, int depth, const QString& id,
                               const QString& name, const QString& projectIcon) {
  auto* box = new QWidget;
  box->setObjectName(QStringLiteral("startPageNameBox"));
  auto* column = new QVBoxLayout(box);
  column->setContentsMargins(2 + depth * kIndent + 16 + 4, 2, 4, 2);
  column->setSpacing(2);
  auto* row = new QHBoxLayout;
  row->setSpacing(10);
  auto* icon = new QLabel;
  const bool folder = id.isEmpty() || (spaces() != nullptr && spaces()->item(id) != nullptr && spaces()->item(id)->folder());
  icon->setPixmap(themeIcon(!projectIcon.isEmpty() ? projectIcon
                            : folder              ? QStringLiteral("cloud-folder")
                                                  : QStringLiteral("cloud"))
                      .pixmap(uiIconSize(kGlyph, kGlyph)));
  row->addWidget(icon);
  auto* field = new NameField;
  field->setObjectName(QStringLiteral("startPageNameField"));
  const bool project = !m_editRoot.isEmpty();
  field->setAccessibleName(m_editTags                  ? tr("Tags")
                           : id.isEmpty() && !project ? tr("Name of the new folder")
                                                      : tr("New name"));
  if (project) {
    // As Project Settings' Display name; emptied, the default name comes
    // back (mitcad#6695).
    field->setMaxLength(200);
    for (const ProjectRow& listed : std::as_const(m_projects)) {
      if (sameRoot(listed.root, m_editRoot)) {
        field->setPlaceholderText(defaultProjectName(listed.root, listed.remoteUrl));
      }
    }
    field->setToolTip(tr("The name shown on this computer; empty, the default name comes back"));
  }
  if (m_editTags) {
    field->setPlaceholderText(tr("Tags, separated by commas"));
    field->setToolTip(tr("Words others find the project by, separated by commas: lower case, spaces become hyphens, at most 12"));
  }
  field->setText(m_editText.isEmpty() && !m_editTags && !project ? name : m_editText);
  // Chosen whole until it is typed in; made again while typing (the rows
  // changed), the cursor stays at the end of what was typed.
  if (field->text() == name) {
    field->selectAll();
  }
  field->setEnabled(!m_editBusy);
  field->enter = [this] { commitName(); };
  field->escape = [this] { cancelName(); };
  connect(field, &QLineEdit::textEdited, this, [this](const QString& text) { m_editText = text; });
  row->addWidget(field, 1);
  column->addLayout(row);
  if (!m_editProblem.isEmpty()) {
    auto* problem = new QLabel(m_editProblem);
    problem->setObjectName(QStringLiteral("startPageNameProblem"));
    problem->setWordWrap(true);
    setRoleStyleSheet(problem, ColorRole::ErrorText);
    column->addWidget(problem);
  }
  m_layout->addWidget(box);
  m_rows << box;
  m_editField = field;
  Q_UNUSED(group);
  Q_UNUSED(parentId);
  new PlaceWatcher(field, [this] {
    if (m_host.placesChanged) {
      m_host.placesChanged();
    }
  });
  // The keyboard in it once it shows.
  TestSync::singleShot(0, field, [field] {
    if (field->isVisible() && field->isEnabled()) {
      field->setFocus(Qt::OtherFocusReason);
    }
  });
}

bool StartGroups::rowHeld() const {
  // A row that is dragged is not down any more.
  if (m_dragging && m_pressed && m_pressed->isVisible()) {
    return true;
  }
  return std::any_of(m_rows.cbegin(), m_rows.cend(), [](const QPointer<QWidget>& widget) {
    return HeldRows::down(qobject_cast<const QAbstractButton*>(widget.data()));
  });
}

void StartGroups::rebuild() {
  // Not between a row's press and its release: the click would be lost.
  if (m_held.putOff(rowHeld())) {
    return;
  }
  if (m_editField) {
    m_editText = m_editField->text();
  }
  clearRows();
  CloudSpaces* cloud = spaces();
  m_groups = cloud != nullptr ? cloud->groups() : spaces::groups(false, QString(), {});
  logged(spaces::groupsLine(m_groups), &m_loggedGroups);
  m_heading = nullptr;
  for (const spaces::Group& group : std::as_const(m_groups)) {
    const bool folded = m_folded.contains(group.key);
    // The cloud's groups under their section's heading (mitcad#2978).
    if (group.cloud() && m_heading == nullptr) {
      addCloudHeading();
    }
    RowInfo header;
    header.kind = RowInfo::Kind::Header;
    header.group = group.key;
    header.id = group.rootId;
    header.name = group.title;
    header.path = group.key;
    auto* headerRow = static_cast<GroupRow*>(addRow(header));
    headerRow->setObjectName(QStringLiteral("startPageGroupHeader"));
    headerRow->setProperty("groupKey", group.key);
    headerRow->setArrow(!folded);
    QStringList rows;
    if (!group.cloud()) {
      QVector<const ProjectRow*> local;
      for (const ProjectRow& project : std::as_const(m_projects)) {
        if (!inCloudGroup(project)) {
          local << &project;
        }
      }
      headerRow->setTrailing(folded && !local.isEmpty() ? QString::number(local.size()) : QString(), false);
      headerRow->setToolTip(tr("The project folders on this computer, Local or Git"));
      for (const ProjectRow* project : std::as_const(local)) {
        const RowMarks marks = m_host.marks ? m_host.marks(*project) : RowMarks();
        rows << QStringLiteral("%1 (%2)").arg(project->name, project->kind == ProjectRow::Kind::Cloud ? QStringLiteral("git")
                                                             : project->kind == ProjectRow::Kind::MitCadCloud
                                                                 ? QStringLiteral("mitcad cloud")
                                                                 : QStringLiteral("local"));
        if (folded) {
          continue;
        }
        if (m_editing && !m_editRoot.isEmpty() && sameRoot(m_editRoot, project->root)) {
          addNameField(group, QString(), 0, QString(), project->name, spaces::projectIcon(*project, marks));
          continue;
        }
        RowInfo info;
        info.kind = RowInfo::Kind::Local;
        info.group = group.key;
        info.root = project->root;
        info.name = project->name;
        info.path = project->name;
        auto* row = static_cast<GroupRow*>(addRow(info));
        row->setObjectName(QStringLiteral("startPageProject"));
        row->setProperty("startPageRoot", project->root);
        // One icon per project: where it lives (mitcad#2336); the sync
        // state in its marks.
        row->setTrailing(marks.text, false);
        QStringList tip{project->name, spaces::kindText(*project)};
        if (!marks.full.isEmpty() && project->kind != ProjectRow::Kind::Local) {
          tip << marks.full;
        }
        // A git project's marks are its Sync Now (mitcad#2344).
        if (project->kind == ProjectRow::Kind::Cloud && !marks.text.isEmpty() && m_host.sync) {
          tip << tr("Click %1 to sync: takes the newer versions and sends yours").arg(marks.text);
          const QString root = project->root;
          const QString name = project->name;
          row->trailingClicked = [this, root, name] {
            qInfo().noquote() << QStringLiteral("Start page sync: %1").arg(logname::project(name));
            m_host.sync(root);
          };
        }
        // The remote's address or path in the tooltip, not as the name
        // (mitcad#5502).
        if (const QString remote = spaces::remoteText(*project); !remote.isEmpty()) {
          tip << remote;
        }
        tip << QDir::toNativeSeparators(project->root);
        row->setToolTip(tip.join(QLatin1Char('\n')));
        row->setAccessibleDescription(spaces::kindText(*project));
        row->setProperty("rowIcon", spaces::projectIcon(*project, marks));
        // Its one icon and its words, for the logs.
        logged(QStringLiteral("Start page project text %1: %2, %3")
                   .arg(project->name, spaces::projectIcon(*project, marks), spaces::kindText(*project)),
               &m_loggedGroup[QStringLiteral("text:") + project->root]);
        // Its marks in words and its tooltip's state (mitcad#2348: what a
        // background sync took or left, and why).
        if (project->kind == ProjectRow::Kind::Cloud) {
          logged(QStringLiteral("Start page project marks %1: %2; tooltip: %3")
                     .arg(project->name, marks.words, marks.full),
                 &m_loggedGroup[QStringLiteral("marks:") + project->root]);
        }
      }
      if (!folded) {
        if (!m_projectsRead) {
          addNote(tr("Reading the projects…"), 0);
        } else if (local.isEmpty()) {
          addNote(tr("No projects yet. Add Project… makes one."), 0);
        }
        RowInfo add;
        add.kind = RowInfo::Kind::Add;
        add.group = group.key;
        add.name = group.addText;
        add.path = group.key;
        auto* addButton = addRow(add);
        addButton->setObjectName(QStringLiteral("startPageAddRow"));
        addButton->setProperty("groupKey", group.key);
        addButton->setToolTip(tr("A new project, a project folder on this computer, or a copy of a git remote"));
        addButton->setProperty("rowIcon", QStringLiteral("add"));
      }
    } else {
      const QString usage = spaces::usageText(group.usage);
      const int count = cloud != nullptr ? cloud->count(group.rootId, group) : -1;
      headerRow->setTrailing(!usage.isEmpty() ? usage : (folded && count > 0 ? QString::number(count) : QString()),
                             spaces::nearlyFull(group.usage));
      QString tip = group.kind == spaces::GroupKind::Public ? tr("Your projects in MitCad Cloud that everyone can see")
                    : group.kind == spaces::GroupKind::Private ? tr("Your private projects in MitCad Cloud")
                                                                : tr("The projects of %1 in MitCad Cloud").arg(group.title);
      const QString usageTip = spaces::usageTip(group.usage, group.title);
      if (!usageTip.isEmpty()) {
        tip += QLatin1Char('\n') + usageTip;
      }
      headerRow->setToolTip(tip);
      if (!folded && cloud != nullptr) {
        if (m_editing && m_editId.isEmpty() && m_editGroup == group.key && m_editParent == group.rootId) {
          addNameField(group, group.rootId, 1, QString(), freeFolderName(cloud, group.rootId));
        }
        if (!cloud->filled(group.rootId)) {
          addNote(cloud->loadError().isEmpty() ? tr("Reading MitCad Cloud…") : cloud->loadError(), 1,
                  !cloud->loadError().isEmpty());
        } else {
          addCloudRows(group, group.rootId, 1, QString(), &rows);
          if (cloud->children(group.rootId, group).isEmpty() && !m_editing) {
            addNote(group.kind == spaces::GroupKind::Organisation ? tr("No projects yet.")
                                                                  : tr("No projects yet. %1 makes one.").arg(plain(group.addText)),
                    1);
          }
        }
        RowInfo add;
        add.kind = RowInfo::Kind::Add;
        add.group = group.key;
        add.parent = group.rootId;
        add.name = group.addText;
        add.path = group.key;
        auto* addButton = addRow(add);
        addButton->setObjectName(QStringLiteral("startPageAddRow"));
        addButton->setProperty("groupKey", group.key);
        addButton->setProperty("rowIcon", QStringLiteral("add"));
        addButton->setToolTip(group.kind == spaces::GroupKind::Public    ? tr("A new project in MitCad Cloud that everyone can see")
                              : group.kind == spaces::GroupKind::Private ? tr("A new private project in MitCad Cloud")
                                                                         : tr("A new project of %1").arg(group.title));
      } else if (cloud != nullptr && cloud->filled(group.rootId)) {
        addCloudRows(group, group.rootId, -1, QString(), &rows); // logged only
      }
    }
    QString& last = m_loggedGroup[group.key];
    logged(spaces::groupLine(group, rows), &last);
  }
  // No cloud group (connected without an account): the heading over the
  // Community row alone.
  if (m_cloudHeading && m_heading == nullptr) {
    addCloudHeading();
  }
  // The rows' icons, drawn for the palette when they are painted.
  for (auto it = m_info.cbegin(); it != m_info.cend(); ++it) {
    auto* row = static_cast<GroupRow*>(const_cast<QAbstractButton*>(it.key()));
    const QString icon = row->property("rowIcon").toString();
    if (!icon.isEmpty()) {
      row->setIconName(icon);
    }
  }
  setShown(m_shownRoot, m_shownCloud);
  if (m_host.placesChanged) {
    m_host.placesChanged();
  }
}

void StartGroups::addCloudRows(const spaces::Group& group, const QString& parentId, int depth, const QString& path,
                               QStringList* logged) {
  CloudSpaces* cloud = spaces();
  if (cloud == nullptr) {
    return;
  }
  // `depth` -1: the rows logged only (a folded group).
  const bool shown = depth >= 0;
  for (const spaces::Item& item : cloud->children(parentId, group)) {
    const QString itemPath = path.isEmpty() ? item.name : QStringLiteral("%1/%2").arg(path, item.name);
    const bool open = item.folder() && m_open.contains(item.id);
    const ProjectRow* copy = item.folder() ? nullptr : workingCopy(item.id);
    if (item.folder()) {
      *logged << (open ? QStringLiteral("%1/ (open)").arg(itemPath) : QStringLiteral("%1/").arg(itemPath));
    } else {
      *logged << (copy != nullptr ? QStringLiteral("%1 (here)").arg(itemPath) : itemPath);
    }
    if (shown) {
      if (m_editing && m_editId == item.id) {
        addNameField(group, parentId, depth, item.id, item.name);
      } else {
        RowInfo info;
        info.kind = item.folder() ? RowInfo::Kind::Folder : RowInfo::Kind::Project;
        info.group = group.key;
        info.id = item.id;
        info.root = copy != nullptr ? copy->root : QString();
        info.name = item.name;
        info.path = itemPath;
        info.depth = depth;
        auto* row = static_cast<GroupRow*>(addRow(info));
        row->setObjectName(item.folder() ? QStringLiteral("startPageCloudFolder") : QStringLiteral("startPageCloudProject"));
        row->setProperty("cloudId", item.id);
        if (item.folder()) {
          row->setArrow(open);
          const int count = cloud->count(item.id, group);
          row->setTrailing(!open && count > 0 ? QString::number(count) : QString(), false);
          row->setProperty("rowIcon", QStringLiteral("cloud-folder"));
          row->setToolTip(QStringList{item.name, tr("A folder in MitCad Cloud"), cloud->pathText(item.id)}.join(
              QLatin1Char('\n')));
        } else {
          const RowMarks marks = copy != nullptr && m_host.marks ? m_host.marks(*copy) : RowMarks();
          row->setTrailing(marks.text, false);
          row->setProperty("rowIcon", copy != nullptr ? spaces::projectIcon(*copy, marks) : QStringLiteral("cloud"));
          QStringList tip{item.name, cloud->pathText(item.id)};
          if (!item.tags.isEmpty()) {
            tip << tr("Tags: %1").arg(item.tags.join(QStringLiteral(", ")));
          }
          tip << (copy != nullptr ? (marks.full.isEmpty() ? tr("MitCad Cloud, working copy here") : marks.full)
                                  : tr("In MitCad Cloud only: opened, it is downloaded"));
          if (copy != nullptr) {
            tip << QDir::toNativeSeparators(copy->root);
          }
          row->setToolTip(tip.join(QLatin1Char('\n')));
        }
      }
    }
    if (open) {
      cloud->fill(item.id);
      if (shown && m_editing && m_editId.isEmpty() && m_editParent == item.id && m_editGroup == group.key) {
        addNameField(group, item.id, depth + 1, QString(), freeFolderName(cloud, item.id));
      }
      if (!cloud->filled(item.id)) {
        if (shown) {
          addNote(tr("Reading…"), depth + 1);
        }
        continue;
      }
      addCloudRows(group, item.id, shown ? depth + 1 : -1, itemPath, logged);
      if (shown) {
        // The folder's own add row: it adds into this folder.
        RowInfo add;
        add.kind = RowInfo::Kind::Add;
        add.group = group.key;
        add.parent = item.id;
        add.name = group.addText;
        add.path = QStringLiteral("%1/%2").arg(group.key, itemPath);
        add.depth = depth + 1;
        auto* addButton = addRow(add);
        addButton->setObjectName(QStringLiteral("startPageAddRow"));
        addButton->setProperty("groupKey", group.key);
        addButton->setProperty("rowIcon", QStringLiteral("add"));
        addButton->setToolTip(tr("A new project in %1").arg(item.name));
      }
    }
  }
}

void StartGroups::rowClicked(QAbstractButton* row) {
  const auto it = m_info.constFind(row);
  if (it == m_info.cend()) {
    return;
  }
  const RowInfo info = it.value();
  const Qt::KeyboardModifiers modifiers = static_cast<GroupRow*>(row)->modifiers;
  switch (info.kind) {
  case RowInfo::Kind::Header:
    toggleFolded(info.group);
    return;
  case RowInfo::Kind::Local:
    m_selected.clear();
    qInfo().noquote() << QStringLiteral("Start page project chosen: %1").arg(logname::project(info.name));
    if (m_host.chooseProject) {
      m_host.chooseProject(info.root);
    }
    return;
  case RowInfo::Kind::Add:
    if (const spaces::Group* group = groupOf(info.group)) {
      qInfo().noquote() << QStringLiteral("Start page add: %1").arg(logname::project(info.path));
      if (m_host.add) {
        m_host.add(*group, info.parent);
      }
    }
    return;
  case RowInfo::Kind::Folder:
  case RowInfo::Kind::Project:
    break;
  }
  // Ctrl or Shift choose several of one group (they move together).
  if (modifiers & (Qt::ControlModifier | Qt::MetaModifier | Qt::ShiftModifier)) {
    if (m_selectedGroup != info.group) {
      m_selected.clear();
      m_selectedGroup = info.group;
    }
    if ((modifiers & Qt::ShiftModifier) && !m_anchor.isEmpty()) {
      // The rows between the anchor and this one, as they stand.
      QStringList order;
      for (const QPointer<QWidget>& widget : std::as_const(m_rows)) {
        const auto found = m_info.constFind(qobject_cast<QAbstractButton*>(widget.data()));
        if (found != m_info.cend() && found->group == info.group &&
            (found->kind == RowInfo::Kind::Folder || found->kind == RowInfo::Kind::Project)) {
          order << found->id;
        }
      }
      const qsizetype from = order.indexOf(m_anchor);
      const qsizetype to = order.indexOf(info.id);
      if (from >= 0 && to >= 0) {
        for (qsizetype i = std::min(from, to); i <= std::max(from, to); ++i) {
          if (!m_selected.contains(order.at(i))) {
            m_selected << order.at(i);
          }
        }
      }
    } else if (m_selected.contains(info.id)) {
      m_selected.removeAll(info.id);
    } else {
      m_selected << info.id;
      m_anchor = info.id;
    }
    QStringList names;
    for (const QString& id : std::as_const(m_selected)) {
      names << (spaces() != nullptr ? spaces()->placeName(id) : id);
    }
    qInfo().noquote() << QStringLiteral("Start page selected: %1")
                             .arg(logname::project(names).join(QStringLiteral(" | ")));
    setShown(m_shownRoot, m_shownCloud);
    return;
  }
  m_selected.clear();
  m_selectedGroup = info.group;
  m_anchor = info.id;
  if (info.kind == RowInfo::Kind::Folder) {
    toggleOpen(info.id);
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page cloud chosen: %1").arg(logname::project(info.path));
  if (!info.root.isEmpty()) {
    if (m_host.chooseProject) {
      m_host.chooseProject(info.root);
    }
  } else if (m_host.chooseCloud) {
    m_host.chooseCloud(info.id);
  }
}

void StartGroups::toggleFolded(const QString& key) {
  const bool fold = !m_folded.contains(key);
  if (fold) {
    m_folded.insert(key);
  } else {
    m_folded.remove(key);
  }
  saveState();
  qInfo().noquote() << QStringLiteral("Start page group %1: %2").arg(fold ? QStringLiteral("folded") : QStringLiteral("unfolded"), key);
  rebuild();
}

void StartGroups::toggleOpen(const QString& id) {
  const bool open = !m_open.contains(id);
  if (open) {
    m_open.insert(id);
  } else {
    m_open.remove(id);
  }
  saveState();
  const QString name = spaces() != nullptr ? spaces()->placeName(id) : id;
  qInfo().noquote() << QStringLiteral("Start page cloud folder %1: %2")
                           .arg(open ? QStringLiteral("opened") : QStringLiteral("closed"), logname::project(name));
  rebuild();
}

void StartGroups::openFolder(const QString& id) {
  CloudSpaces* cloud = spaces();
  if (cloud == nullptr) {
    return;
  }
  // The folder and every folder above it open, its group unfolded.
  bool changed = false;
  for (QString at = id; !at.isEmpty();) {
    const spaces::Item* item = cloud->item(at);
    if (item == nullptr) {
      break;
    }
    if (item->folder() && !m_open.contains(at)) {
      m_open.insert(at);
      changed = true;
    }
    at = item->parentId;
  }
  for (const spaces::Group& group : std::as_const(m_groups)) {
    if (const spaces::Item* item = cloud->item(id); item != nullptr && spaces::inGroup(*item, group) &&
                                                   m_folded.remove(group.key)) {
      changed = true;
    }
  }
  if (changed) {
    saveState();
    rebuild();
  }
}

void StartGroups::rowMenu(QAbstractButton* row, const QPoint& global) {
  const auto found = m_info.constFind(row);
  if (found == m_info.cend()) {
    return;
  }
  const RowInfo info = found.value();
  if (info.kind == RowInfo::Kind::Header) {
    // A copy: the groups may be made again while the menu is open.
    if (const spaces::Group* group = groupOf(info.group); group != nullptr && group->cloud()) {
      const spaces::Group copy = *group;
      headerMenu(copy, global);
    }
    return;
  }
  if (info.kind == RowInfo::Kind::Add) {
    return;
  }
  QMenu menu(this);
  const auto logMenu = [&menu] {
    QStringList entries;
    for (const QAction* entry : menu.actions()) {
      if (!entry->isSeparator()) {
        entries << entry->text() + (entry->isEnabled() ? QString() : QStringLiteral(" (off)"));
      }
    }
    qInfo().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  };
  if (info.kind == RowInfo::Kind::Local) {
    const ProjectRow* project = nullptr;
    for (const ProjectRow& each : std::as_const(m_projects)) {
      if (sameRoot(each.root, info.root)) {
        project = &each;
      }
    }
    menu.setToolTipsVisible(true);
    QAction* open = menu.addAction(tr("Open"));
    // The name shown on this computer (mitcad#6695), where Project Settings
    // has it.
    QAction* rename = menu.addAction(tr("Rename…"));
    rename->setEnabled(m_host.renameProject && project != nullptr &&
                       (project->kind == ProjectRow::Kind::Local || project->kind == ProjectRow::Kind::Cloud));
    // A MitCad Cloud project is listed here only while its cloud group is
    // not shown (inCloudGroup), and is renamed in that group (mitcad#7019).
    rename->setToolTip(
        project != nullptr && project->kind == ProjectRow::Kind::MitCadCloud
            ? tr("A MitCad Cloud project is renamed in its group under MitCad Cloud; sign in with its account first")
            : tr("Changes the name shown on this computer; the project's folder keeps its name"));
    QAction* move = menu.addAction(tr("Move Project to MitCad Cloud…"));
    const bool canMove = project != nullptr && project->kind != ProjectRow::Kind::MitCadCloud && spaces() != nullptr &&
                         spaces()->available();
    move->setEnabled(canMove);
    if (!canMove) {
      // Signing in does not turn it on for a MitCad Cloud project (mitcad#7029).
      move->setToolTip(project != nullptr && project->kind == ProjectRow::Kind::MitCadCloud
                           ? tr("The project is in MitCad Cloud already")
                           : tr("Turn on MitCad Cloud and sign in with an account first"));
    }
    // A git project's Sync Now, as the Projects panel has it.
    QAction* sync = nullptr;
    if (project != nullptr && project->kind == ProjectRow::Kind::Cloud && m_host.sync) {
      sync = menu.addAction(tr("Sync Now"));
      sync->setToolTip(tr("Takes the project's newer versions and sends yours"));
    }
    QAction* remove = menu.addAction(tr("Remove from List"));
    // It deletes nothing, said before it is chosen (mitcad#6695).
    remove->setToolTip(tr("Takes the project off this list; its folder and designs stay on this computer"));
    logMenu();
    qInfo().noquote() << QStringLiteral("Context menu tooltip: %1: %2").arg(rename->text(), rename->toolTip());
    if (!canMove) {
      qInfo().noquote() << QStringLiteral("Context menu tooltip: %1: %2").arg(move->text(), move->toolTip());
    }
    qInfo().noquote() << QStringLiteral("Context menu tooltip: %1: %2").arg(remove->text(), remove->toolTip());
    if (m_host.menuShown) {
      m_host.menuShown(QStringLiteral("project"));
    }
    QAction* chosen = execMenu(&menu, global);
    if (chosen != nullptr && chosen == sync) {
      qInfo().noquote() << QStringLiteral("Start page sync: %1").arg(logname::project(info.name));
      m_host.sync(info.root);
    } else if (chosen == open && m_host.chooseProject) {
      m_host.chooseProject(info.root);
    } else if (chosen != nullptr && chosen == rename) {
      startProjectRename(info.root);
    } else if (chosen == move && m_host.moveToCloud) {
      m_host.moveToCloud(info.root);
    } else if (chosen == remove && m_host.removeFromList) {
      m_host.removeFromList(info.root);
    }
    return;
  }
  CloudSpaces* cloud = spaces();
  const spaces::Group* groupFound = groupOf(info.group);
  const spaces::Item* item = cloud != nullptr ? cloud->item(info.id) : nullptr;
  if (cloud == nullptr || groupFound == nullptr || item == nullptr) {
    return;
  }
  // Copies: what was fetched and the groups may change while the menu is
  // open.
  const spaces::Item entry = *item;
  const spaces::Group groupCopy = *groupFound;
  const spaces::Group* group = &groupCopy;
  const bool folder = entry.folder();
  // Several chosen with Ctrl or Shift, this one among them: they move
  // together.
  const QStringList moving = m_selected.contains(entry.id) && m_selected.size() > 1 ? m_selected : QStringList{entry.id};
  QAction* open = menu.addAction(tr("Open"));
  QAction* rename = menu.addAction(tr("Rename…"));
  rename->setEnabled(entry.manageable());
  // A project's tags are on its card (mitcad#2363), not in this menu.
  QAction* tagsAction = nullptr;
  QAction* moveTo = menu.addAction(tr("Move to Folder…"));
  moveTo->setEnabled(entry.manageable());
  QAction* newFolder = menu.addAction(tr("New Folder"));
  const spaces::Item* parent = cloud->item(entry.parentId);
  const bool canAdd = folder ? entry.editable()
                             : (parent != nullptr ? parent->editable()
                                                  : group->role == QLatin1String("editor") ||
                                                        group->role == QLatin1String("manager"));
  newFolder->setEnabled(canAdd);
  QAction* makePrivate = nullptr;
  QAction* makePublic = nullptr;
  if (!folder && group->kind == spaces::GroupKind::Public && cloud->pro()) {
    makePrivate = menu.addAction(tr("Make Private…"));
    makePrivate->setEnabled(entry.manageable());
  }
  if (!folder && group->kind == spaces::GroupKind::Private) {
    makePublic = menu.addAction(tr("Make Public…"));
    makePublic->setEnabled(entry.manageable());
  }
  // A personal space's folder is only a place, its owner's own: the
  // service takes no rights on it (mitcad-cloud#52, mitcad#2386); its
  // projects have theirs.
  QAction* rights = nullptr;
  if (!folder || group->kind == spaces::GroupKind::Organisation) {
    rights = menu.addAction(tr("Rights…"));
  }
  QAction* web = menu.addAction(tr("View on the Web"));
  QAction* download = nullptr;
  QAction* removeHere = nullptr;
  if (!folder) {
    download = menu.addAction(tr("Download a Copy…"));
    removeHere = menu.addAction(tr("Remove from This Computer"));
    removeHere->setEnabled(!info.root.isEmpty());
  }
  menu.addSeparator();
  QAction* remove = menu.addAction(tr("Delete from MitCad Cloud…"));
  remove->setEnabled(entry.manageable());
  logMenu();
  if (m_host.menuShown) {
    m_host.menuShown(folder ? QStringLiteral("cloud folder") : QStringLiteral("cloud project"));
  }
  QAction* chosen = execMenu(&menu, global);
  if (chosen == nullptr) {
    return;
  }
  if (chosen == open) {
    if (folder) {
      openFolder(entry.id);
      if (!m_open.contains(entry.id)) {
        toggleOpen(entry.id);
      }
    } else if (!info.root.isEmpty() && m_host.chooseProject) {
      m_host.chooseProject(info.root);
    } else if (m_host.chooseCloud) {
      m_host.chooseCloud(entry.id);
    }
  } else if (chosen == rename) {
    startRename(entry.id);
  } else if (chosen == tagsAction) {
    startTags(entry.id);
  } else if (chosen == moveTo) {
    moveToFolder(moving);
  } else if (chosen == newFolder) {
    startNewFolder(*group, folder ? entry.id : entry.parentId);
  } else if (chosen == makePrivate) {
    this->makePrivate(entry.id, true);
  } else if (chosen == makePublic) {
    this->makePrivate(entry.id, false);
  } else if (chosen == rights) {
    if (!info.root.isEmpty() && m_host.rights) {
      m_host.rights(info.root);
    } else if (m_host.viewOnWeb) {
      m_host.viewOnWeb(entry.id);
    }
  } else if (chosen == web && m_host.viewOnWeb) {
    m_host.viewOnWeb(entry.id);
  } else if (chosen == download && m_host.downloadCopy) {
    m_host.downloadCopy(entry.id);
  } else if (chosen == removeHere && m_host.removeWorkingCopy) {
    m_host.removeWorkingCopy(info.root, entry.name);
  } else if (chosen == remove) {
    deleteEntry(entry.id);
  }
}

void StartGroups::headerMenu(const spaces::Group& group, const QPoint& global) {
  QMenu menu(this);
  QAction* newFolder = menu.addAction(tr("New Folder"));
  newFolder->setEnabled(group.role == QLatin1String("editor") || group.role == QLatin1String("manager"));
  QAction* add = menu.addAction(group.addText);
  qInfo().noquote() << QStringLiteral("Context menu: %1 | %2").arg(newFolder->text(), add->text());
  if (m_host.menuShown) {
    m_host.menuShown(QStringLiteral("cloud group"));
  }
  QAction* chosen = execMenu(&menu, global);
  if (chosen == newFolder) {
    startNewFolder(group, group.rootId);
  } else if (chosen == add && m_host.add) {
    m_host.add(group, group.rootId);
  }
}

void StartGroups::startRename(const QString& id) {
  CloudSpaces* cloud = spaces();
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  if (item == nullptr) {
    return;
  }
  m_editing = true;
  m_editRoot.clear();
  m_editId = id;
  m_editParent = item->parentId;
  m_editGroup.clear();
  for (const spaces::Group& group : std::as_const(m_groups)) {
    if (spaces::inGroup(*item, group)) {
      m_editGroup = group.key;
      break;
    }
  }
  m_editText = item->name;
  m_editTags = false;
  m_editProblem.clear();
  m_editBusy = false;
  qInfo().noquote() << QStringLiteral("Start page name field: %1").arg(logname::project(item->name));
  rebuild();
}

void StartGroups::startTags(const QString& id) {
  CloudSpaces* cloud = spaces();
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  if (item == nullptr || item->folder()) {
    return;
  }
  m_editing = true;
  m_editRoot.clear();
  m_editTags = true;
  m_editId = id;
  m_editParent = item->parentId;
  m_editGroup.clear();
  for (const spaces::Group& group : std::as_const(m_groups)) {
    if (spaces::inGroup(*item, group)) {
      m_editGroup = group.key;
      break;
    }
  }
  m_editText = spaces::tagsText(item->tags);
  m_editProblem.clear();
  m_editBusy = false;
  qInfo().noquote() << QStringLiteral("Start page tags field: %1 (%2)")
                           .arg(logname::project(item->name),
                                item->tags.isEmpty() ? QStringLiteral("none") : item->tags.join(QStringLiteral(" | ")));
  rebuild();
}

void StartGroups::startNewFolder(const spaces::Group& group, const QString& parentId) {
  CloudSpaces* cloud = spaces();
  if (cloud == nullptr) {
    return;
  }
  m_editing = true;
  m_editRoot.clear();
  m_editId.clear();
  m_editParent = parentId;
  m_editGroup = group.key;
  m_editText = freeFolderName(cloud, parentId);
  m_editTags = false;
  m_editProblem.clear();
  m_editBusy = false;
  // Inside a folder: it opens, so that the new one shows in it.
  if (parentId != group.rootId && !m_open.contains(parentId)) {
    m_open.insert(parentId);
    saveState();
  }
  m_folded.remove(group.key);
  qInfo().noquote() << QStringLiteral("Start page name field: %1").arg(logname::project(m_editText));
  rebuild();
}

void StartGroups::startProjectRename(const QString& root) {
  const ProjectRow* project = nullptr;
  for (const ProjectRow& each : std::as_const(m_projects)) {
    if (sameRoot(each.root, root)) {
      project = &each;
    }
  }
  if (project == nullptr) {
    return; // read again meanwhile, and gone
  }
  m_editing = true;
  m_editRoot = project->root;
  m_editId.clear();
  m_editParent.clear();
  m_editGroup.clear();
  m_editText = project->name;
  m_editTags = false;
  m_editProblem.clear();
  m_editBusy = false;
  m_editField = nullptr; // a name being typed elsewhere is given up
  qInfo().noquote() << QStringLiteral("Start page name field: %1").arg(project->name);
  rebuild();
}

void StartGroups::commitProjectName(const QString& name) {
  const QString root = m_editRoot;
  const auto is = [&root](const ProjectRow& each) { return sameRoot(each.root, root); };
  const auto before = std::find_if(m_projects.cbegin(), m_projects.cend(), is);
  if (before != m_projects.cend() && name != before->name) {
    QString problem;
    if (!m_host.renameProject || !m_host.renameProject(root, name, &problem)) {
      m_editProblem = problem;
      qInfo().noquote() << QStringLiteral("Start page name refused: %1").arg(logname::text(problem));
      rebuild();
      return;
    }
    // Shown at once; the page's read of the projects brings the same. The
    // rows may be new ones since the call.
    if (const auto now = std::find_if(m_projects.begin(), m_projects.end(), is); now != m_projects.end()) {
      now->displayName = name;
      now->name = name.isEmpty() ? defaultProjectName(now->root, now->remoteUrl) : name;
      qInfo().noquote() << QStringLiteral("Start page project renamed: %1").arg(now->name);
    }
  }
  m_editing = false;
  m_editRoot.clear();
  m_editProblem.clear();
  m_editText.clear();
  rebuild();
}

void StartGroups::commitName() {
  if (m_editing && !m_editRoot.isEmpty()) {
    m_editText = (m_editField ? m_editField->text() : m_editText).trimmed();
    commitProjectName(QString(m_editText));
    return;
  }
  CloudSpaces* cloud = spaces();
  if (!m_editing || m_editBusy || cloud == nullptr) {
    return;
  }
  const QString name = m_editField ? m_editField->text().trimmed() : m_editText.trimmed();
  m_editText = name;
  if (m_editTags) {
    m_editBusy = true;
    if (m_editField) {
      m_editField->setEnabled(false);
    }
    cloud->setTags(m_editId, spaces::tagsFromText(name), [this](const QString& error, bool) {
      m_editBusy = false;
      m_editing = false;
      m_editTags = false;
      m_editProblem.clear();
      m_editText.clear();
      if (!error.isEmpty() && m_host.notice) {
        m_host.notice(error, false, true);
      }
      rebuild();
    });
    return;
  }
  const QString problem = spaces::nameProblem(name);
  if (!problem.isEmpty()) {
    m_editProblem = problem;
    qInfo().noquote() << QStringLiteral("Start page name refused: %1").arg(logname::text(problem));
    rebuild();
    return;
  }
  m_editBusy = true;
  if (m_editField) {
    m_editField->setEnabled(false);
  }
  const auto finish = [this, name](const QString& error, bool taken) {
    m_editBusy = false;
    if (!error.isEmpty() && taken) {
      // Asked again in place, with the reason under the name.
      m_editProblem = error;
      qInfo().noquote() << QStringLiteral("Start page name refused: %1").arg(logname::text(error));
      rebuild();
      return;
    }
    m_editing = false;
    m_editProblem.clear();
    m_editText.clear();
    if (!error.isEmpty() && m_host.notice) {
      m_host.notice(error, false, true);
    }
    rebuild();
  };
  if (m_editId.isEmpty()) {
    cloud->newFolder(m_editParent, name, [finish](const QString& error, bool taken, const QString&) { finish(error, taken); });
  } else {
    cloud->rename(m_editId, name, finish);
  }
}

void StartGroups::cancelName() {
  if (!m_editing || m_editBusy) {
    return;
  }
  m_editing = false;
  m_editRoot.clear();
  m_editTags = false;
  m_editProblem.clear();
  m_editText.clear();
  qInfo().noquote() << QStringLiteral("Start page name field: canceled");
  rebuild();
}

void StartGroups::moveToFolder(const QStringList& ids) {
  CloudSpaces* cloud = spaces();
  if (cloud == nullptr || ids.isEmpty()) {
    return;
  }
  const spaces::Item* firstFound = cloud->item(ids.first());
  const spaces::Space* spaceFound = cloud->spaceOf(ids.first());
  if (firstFound == nullptr || spaceFound == nullptr) {
    return;
  }
  // Copies: what was fetched changes while the picker is open.
  const spaces::Item firstCopy = *firstFound;
  const spaces::Space spaceCopy = *spaceFound;
  const spaces::Item* first = &firstCopy;
  const spaces::Space* space = &spaceCopy;
  const QString what = ids.size() == 1 ? first->name
                                       : QCoreApplication::translate("StartGroups", "%n projects", nullptr,
                                                                     static_cast<int>(ids.size()));
  // The picker: the space's folders as fetched, its top first; a folder
  // opened in it fetches its own (fill), New Folder makes one in the
  // folder chosen.
  QDialog dialog(window());
  dialog.setWindowTitle(tr("Move to Folder"));
  dialog.setMinimumWidth(uiIconSize(380));
  auto* layout = new QVBoxLayout(&dialog);
  auto* heading = new QLabel(tr("Move %1 to:").arg(what));
  heading->setWordWrap(true);
  layout->addWidget(heading);
  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("startMoveFolders"));
  panel::setCompactIndentation(tree, panel::Indent::Tree);
  tree->setHeaderHidden(true);
  tree->setColumnCount(1);
  tree->setIconSize(uiIconSize(16, 16));
  tree->setMinimumHeight(uiIconSize(220));
  layout->addWidget(tree);
  auto* problem = new QLabel;
  problem->setWordWrap(true);
  setRoleStyleSheet(problem, ColorRole::ErrorText);
  problem->hide();
  layout->addWidget(problem);
  auto* buttons = new QDialogButtonBox;
  QPushButton* make = buttons->addButton(tr("New Folder"), QDialogButtonBox::ActionRole);
  buttons->addButton(QDialogButtonBox::Cancel);
  QPushButton* moveButton = buttons->addButton(tr("Move"), QDialogButtonBox::AcceptRole);
  moveButton->setDefault(true);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  const QString topName =
      space->personal() ? (first->isPrivate ? tr("My private projects") : tr("My public projects")) : space->name;
  const auto fillTree = [&] {
    const QString current = tree->currentItem() != nullptr ? tree->currentItem()->data(0, Qt::UserRole).toString()
                                                           : first->parentId;
    tree->clear();
    auto* top = new QTreeWidgetItem(tree);
    top->setText(0, tr("%1 (the top)").arg(topName));
    top->setIcon(0, themeIcon(QStringLiteral("cloud")));
    top->setData(0, Qt::UserRole, space->rootId);
    top->setData(0, Qt::UserRole + 1, topName);
    QHash<QString, QTreeWidgetItem*> items{{space->rootId, top}};
    // Parents before children: walk from the top down.
    QStringList queue{space->rootId};
    while (!queue.isEmpty()) {
      const QString parent = queue.takeFirst();
      QVector<spaces::Item> folders;
      for (const spaces::Item& each : cloud->items()) {
        if (each.parentId == parent && each.folder()) {
          folders << each;
        }
      }
      std::sort(folders.begin(), folders.end(), [](const spaces::Item& a, const spaces::Item& b) {
        return a.name.compare(b.name, Qt::CaseInsensitive) < 0;
      });
      for (const spaces::Item& folder : std::as_const(folders)) {
        auto* row = new QTreeWidgetItem(items.value(parent));
        row->setText(0, folder.name);
        row->setIcon(0, themeIcon(QStringLiteral("cloud-folder")));
        row->setData(0, Qt::UserRole, folder.id);
        row->setData(0, Qt::UserRole + 1, cloud->pathText(folder.id).section(QStringLiteral(" › "), 1));
        // A folder that is moved cannot take itself.
        const bool itself = ids.contains(folder.id);
        row->setDisabled(itself || !folder.editable());
        row->setChildIndicatorPolicy(cloud->filled(folder.id) ? QTreeWidgetItem::DontShowIndicatorWhenChildless
                                                              : QTreeWidgetItem::ShowIndicator);
        items.insert(folder.id, row);
        if (!itself) {
          queue << folder.id;
        }
      }
    }
    // Open where the contents are known; another opens (and is fetched)
    // when it is unfolded.
    for (auto it = items.cbegin(); it != items.cend(); ++it) {
      if (cloud->filled(it.key())) {
        it.value()->setExpanded(true);
      }
    }
    if (QTreeWidgetItem* again = items.value(current)) {
      tree->setCurrentItem(again);
    } else {
      tree->setCurrentItem(top);
    }
  };
  fillTree();
  connect(tree, &QTreeWidget::itemExpanded, &dialog, [cloud](QTreeWidgetItem* row) {
    cloud->fill(row->data(0, Qt::UserRole).toString());
  });
  const QMetaObject::Connection refill = connect(cloud, &CloudSpaces::changed, &dialog, [&] { fillTree(); });
  const QPointer<QDialog> alive(&dialog);
  connect(make, &QPushButton::clicked, &dialog, [&] {
    const QString parent = tree->currentItem() != nullptr ? tree->currentItem()->data(0, Qt::UserRole).toString()
                                                          : space->rootId;
    make->setEnabled(false);
    cloud->newFolder(parent, freeFolderName(cloud, parent), [&, alive](const QString& error, bool, const QString& id) {
      // The picker closed before the answer: nothing of it to update.
      if (!alive) {
        return;
      }
      make->setEnabled(true);
      problem->setVisible(!error.isEmpty());
      problem->setText(error);
      fillTree();
      for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
        if ((*it)->data(0, Qt::UserRole).toString() == id) {
          tree->setCurrentItem(*it);
        }
      }
      logDialogPlaces(&dialog, QStringLiteral("Move to Folder"), tree);
    });
  });
  QString target;
  connect(moveButton, &QPushButton::clicked, &dialog, [&] {
    if (tree->currentItem() == nullptr || tree->currentItem()->isDisabled()) {
      return;
    }
    target = tree->currentItem()->data(0, Qt::UserRole).toString();
    dialog.accept();
  });
  connect(tree, &QTreeWidget::currentItemChanged, &dialog,
          [moveButton](QTreeWidgetItem* row) { moveButton->setEnabled(row != nullptr && !row->isDisabled()); });
  qInfo().noquote() << QStringLiteral("Start page move to folder: shown for %1").arg(logname::project(what));
  logDialogPlaces(&dialog, QStringLiteral("Move to Folder"), tree);
  const int result = execDialog(&dialog);
  disconnect(refill);
  if (result != QDialog::Accepted || target.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page move to folder: canceled");
    return;
  }
  qInfo().noquote() << QStringLiteral("Start page move to folder: %1").arg(logname::project(cloud->placeName(target)));
  cloud->move(ids, target, [this](const QString& error, bool) {
    if (!error.isEmpty() && m_host.notice) {
      m_host.notice(error, false, true);
    }
  });
  m_selected.clear();
}

void StartGroups::deleteEntry(const QString& id) {
  CloudSpaces* cloud = spaces();
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  if (item == nullptr) {
    return;
  }
  const spaces::Item entry = *item;
  const auto finish = [this](const QString& error, bool) {
    if (!error.isEmpty() && m_host.notice) {
      m_host.notice(error, false, true);
    }
  };
  if (entry.folder()) {
    // An empty folder goes without asking; one with projects asks with
    // their count. Its contents fetched first when they were not yet.
    if (!cloud->filled(id)) {
      cloud->fill(id);
      if (m_host.notice) {
        m_host.notice(tr("Reading %1 first: choose Delete from MitCad Cloud… again in a moment.").arg(entry.name),
                      false, false);
      }
      return;
    }
    int projects = 0;
    QStringList names;
    QStringList queue{id};
    while (!queue.isEmpty()) {
      const QString parent = queue.takeFirst();
      for (const spaces::Item& each : cloud->items()) {
        if (each.parentId == parent) {
          if (each.folder()) {
            queue << each.id;
          } else {
            ++projects;
            names << each.name;
          }
        }
      }
    }
    bool hasFolders = false;
    for (const spaces::Item& each : cloud->items()) {
      hasFolders = hasFolders || (each.parentId == id && each.folder());
    }
    if (projects == 0 && !hasFolders) {
      qInfo().noquote() << QStringLiteral("Start page delete: %1 (empty, not asked)").arg(logname::project(entry.name));
      cloud->remove(id, finish);
      return;
    }
    QDialog dialog(window());
    dialog.setWindowTitle(tr("Delete from MitCad Cloud"));
    auto* layout = new QVBoxLayout(&dialog);
    auto* question = new QLabel(QCoreApplication::translate("StartGroups", "Delete the folder %1 and its %n projects?",
                                                            nullptr, projects)
                                    .arg(entry.name));
    question->setWordWrap(true);
    QFont bold = question->font();
    bold.setBold(true);
    question->setFont(bold);
    layout->addWidget(question);
    names.sort(Qt::CaseInsensitive);
    auto* what = new QLabel(tr("%1 and everything in it are deleted from MitCad Cloud: %2.")
                                .arg(entry.name, names.join(QStringLiteral(", "))));
    what->setWordWrap(true);
    layout->addWidget(what);
    auto* kept = new QLabel(tr("Their working copies on this computer stay as local folders."));
    kept->setWordWrap(true);
    setRoleStyleSheet(kept, ColorRole::TextSecondary);
    layout->addWidget(kept);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    QPushButton* yes = buttons->addButton(tr("Delete"), QDialogButtonBox::DestructiveRole);
    buttons->button(QDialogButtonBox::Cancel)->setDefault(true);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    connect(yes, &QPushButton::clicked, &dialog, &QDialog::accept);
    qInfo().noquote() << QStringLiteral("Start page delete: asked for %1 (%2 projects)")
                             .arg(logname::project(entry.name)).arg(projects);
    logDialogPlaces(&dialog, QStringLiteral("Delete from MitCad Cloud"), nullptr);
    if (execDialog(&dialog) != QDialog::Accepted) {
      qInfo().noquote() << QStringLiteral("Start page delete: canceled");
      return;
    }
    cloud->remove(id, finish);
    return;
  }
  // A project: one confirmation that names it and says what happens.
  const ProjectRow* copy = workingCopy(id);
  if (!confirmProjectDelete(window(), entry.name, copy != nullptr ? copy->root : QString())) {
    return;
  }
  cloud->remove(id, finish);
}

bool StartGroups::confirmProjectDelete(QWidget* parent, const QString& name, const QString& workingCopy) {
  QDialog dialog(parent);
  dialog.setWindowTitle(tr("Delete from MitCad Cloud"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* question = new QLabel(tr("Delete %1 from MitCad Cloud?").arg(name));
  question->setWordWrap(true);
  QFont bold = question->font();
  bold.setBold(true);
  question->setFont(bold);
  layout->addWidget(question);
  auto* what = new QLabel(tr("%1 and its versions are deleted from MitCad Cloud: no one can open it there and its "
                             "links stop working.")
                              .arg(name));
  what->setWordWrap(true);
  layout->addWidget(what);
  if (!workingCopy.isEmpty()) {
    auto* kept = new QLabel(tr("Its working copy stays on this computer as a local folder, %1, in Projects.")
                                .arg(QDir::toNativeSeparators(workingCopy)));
    kept->setWordWrap(true);
    setRoleStyleSheet(kept, ColorRole::TextSecondary);
    layout->addWidget(kept);
  }
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* yes = buttons->addButton(tr("Delete"), QDialogButtonBox::DestructiveRole);
  buttons->button(QDialogButtonBox::Cancel)->setDefault(true);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(yes, &QPushButton::clicked, &dialog, &QDialog::accept);
  qInfo().noquote() << QStringLiteral("Start page delete: asked for %1").arg(logname::project(name));
  logDialogPlaces(&dialog, QStringLiteral("Delete from MitCad Cloud"), nullptr);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Start page delete: canceled");
    return false;
  }
  return true;
}

void StartGroups::makePrivate(const QString& id, bool makePrivate) {
  CloudSpaces* cloud = spaces();
  const spaces::Item* item = cloud != nullptr ? cloud->item(id) : nullptr;
  if (item == nullptr) {
    return;
  }
  const QString name = item->name;
  QString licence;
  if (!makePrivate) {
    // Private to public: the license, with the notice of a new public
    // project.
    const std::optional<QString> chosen = askCloudMakePublic(window(), name);
    if (!chosen) {
      return;
    }
    licence = *chosen;
  } else {
    QDialog dialog(window());
    dialog.setWindowTitle(tr("Make Private"));
    auto* layout = new QVBoxLayout(&dialog);
    auto* question = new QLabel(tr("Make %1 a private project?").arg(name));
    QFont bold = question->font();
    bold.setBold(true);
    question->setFont(bold);
    layout->addWidget(question);
    auto* what = new QLabel(tr("Only you and those you give rights see it from now on. It moves to My private "
                               "projects, in the same folder. Copies already made stay with their makers."));
    what->setWordWrap(true);
    layout->addWidget(what);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    QPushButton* yes = buttons->addButton(tr("Make Private"), QDialogButtonBox::AcceptRole);
    yes->setDefault(true);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    connect(yes, &QPushButton::clicked, &dialog, &QDialog::accept);
    qInfo().noquote() << QStringLiteral("Start page make private: asked for %1").arg(logname::project(name));
    logDialogPlaces(&dialog, QStringLiteral("Make Private"), nullptr);
    if (execDialog(&dialog) != QDialog::Accepted) {
      return;
    }
  }
  cloud->setPrivate(id, makePrivate, licence, [this](const QString& error, bool) {
    if (!error.isEmpty() && m_host.notice) {
      m_host.notice(error, false, true);
    }
  });
}

QAbstractButton* StartGroups::rowAt(const QPoint& global) const {
  for (auto it = m_info.cbegin(); it != m_info.cend(); ++it) {
    const QAbstractButton* row = it.key();
    if (row->isVisible() && row->rect().contains(row->mapFromGlobal(global))) {
      return const_cast<QAbstractButton*>(row);
    }
  }
  return nullptr;
}

void StartGroups::setDropTarget(QAbstractButton* row) {
  if (row == m_dropTarget) {
    return;
  }
  if (m_dropTarget) {
    static_cast<GroupRow*>(m_dropTarget.data())->setDropTarget(false);
  }
  m_dropTarget = row;
  if (row != nullptr) {
    static_cast<GroupRow*>(row)->setDropTarget(true);
  }
}

void StartGroups::dragMoved(QAbstractButton* source, const QPoint& global) {
  const auto from = m_info.constFind(source);
  if (from == m_info.cend()) {
    return;
  }
  if (!m_dragging) {
    if ((global - m_pressAt).manhattanLength() < QApplication::startDragDistance()) {
      return;
    }
    m_dragging = true;
    CloudSpaces* cloud = spaces();
    const spaces::Item* item = cloud != nullptr ? cloud->item(from->id) : nullptr;
    // Only what the account may move.
    if (item == nullptr || !item->manageable()) {
      m_dragging = false;
      m_pressed = nullptr;
      return;
    }
    if (!m_selected.contains(from->id)) {
      m_selected = QStringList{from->id};
      m_selectedGroup = from->group;
    }
    source->setDown(false);
  }
  // A folder or the header of the same group, never one that moves or is
  // below one that moves.
  QAbstractButton* target = rowAt(global);
  const auto to = target != nullptr ? m_info.constFind(target) : m_info.cend();
  bool allowed = to != m_info.cend() && to->group == from->group &&
                 (to->kind == RowInfo::Kind::Folder || to->kind == RowInfo::Kind::Header);
  if (allowed && to->kind == RowInfo::Kind::Folder) {
    CloudSpaces* cloud = spaces();
    for (QString at = to->id; !at.isEmpty() && cloud != nullptr;) {
      if (m_selected.contains(at)) {
        allowed = false;
        break;
      }
      const spaces::Item* item = cloud->item(at);
      at = item != nullptr ? item->parentId : QString();
    }
  }
  setDropTarget(allowed ? target : nullptr);
}

void StartGroups::dragEnded(QAbstractButton* source, const QPoint& global) {
  dragMoved(source, global);
  QAbstractButton* target = m_dropTarget;
  setDropTarget(nullptr);
  CloudSpaces* cloud = spaces();
  if (target == nullptr || cloud == nullptr) {
    qInfo().noquote() << QStringLiteral("Start page dropped: nowhere");
    return;
  }
  // A folder's id, or the group's root for its header.
  const RowInfo to = m_info.value(target);
  const QString toId = to.id;
  QStringList names;
  for (const QString& id : std::as_const(m_selected)) {
    names << cloud->placeName(id);
  }
  qInfo().noquote() << QStringLiteral("Start page dropped: %1 on %2")
                           .arg(logname::project(names).join(QStringLiteral(", ")), logname::project(to.name));
  const QStringList ids = m_selected;
  m_selected.clear();
  // Later, so that the press and release are done before the rows change.
  TestSync::singleShot(0, this, [this, ids, toId] {
    if (CloudSpaces* spaces = this->spaces()) {
      spaces->move(ids, toId, [this](const QString& error, bool) {
        if (!error.isEmpty() && m_host.notice) {
          m_host.notice(error, false, true);
        }
      });
    }
  });
}

bool StartGroups::eventFilter(QObject* watched, QEvent* event) { return QWidget::eventFilter(watched, event); }

void StartGroups::addPlaces(QStringList* lines) const {
  const auto add = [lines](const QString& name, const QWidget* widget) {
    if (widget == nullptr || !widget->isVisible()) {
      return;
    }
    const QRegion visible = widget->visibleRegion();
    if (visible.isEmpty()) {
      return;
    }
    const QPoint at = widget->mapTo(widget->window(), visible.boundingRect().center());
    *lines << QStringLiteral("Start page %1 at %2,%3").arg(name).arg(at.x()).arg(at.y());
  };
  for (const QPointer<QWidget>& widget : m_rows) {
    const auto* row = qobject_cast<const QAbstractButton*>(widget.data());
    const auto found = row != nullptr ? m_info.constFind(row) : m_info.cend();
    if (found == m_info.cend()) {
      continue;
    }
    switch (found->kind) {
    case RowInfo::Kind::Header:
      add(QStringLiteral("group ") + found->group, row);
      break;
    case RowInfo::Kind::Local:
      add(QStringLiteral("project ") + found->name, row);
      break;
    case RowInfo::Kind::Folder:
      add(QStringLiteral("cloud folder ") + found->path, row);
      break;
    case RowInfo::Kind::Project:
      add(QStringLiteral("cloud project ") + found->path, row);
      break;
    case RowInfo::Kind::Add:
      add(QStringLiteral("add ") + found->path, row);
      break;
    }
  }
  if (m_editField) {
    add(QStringLiteral("name field"), m_editField);
  }
  if (m_heading) {
    add(QStringLiteral("cloud heading"), m_heading);
  }
}

} // namespace mitcad
