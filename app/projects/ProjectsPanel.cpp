// SPDX-License-Identifier: MIT
#include "ProjectsPanel.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <utility>

#include <QAbstractItemDelegate>
#include <QAction>
#include <QApplication>
#include <QDateTime>
#include <QDir>
#include <QDockWidget>
#include <QDragEnterEvent>
#include <QDragLeaveEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QGuiApplication>
#include <QHeaderView>
#include <QHideEvent>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QLocale>
#include <QMainWindow>
#include <QMetaObject>
#include <QMenu>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPixmap>
#include <QScopedValueRollback>
#include <QScrollBar>
#include <QStyle>
#include <QStyleOptionViewItem>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../files/BackgroundSync.hpp"
#include "../files/DesignPresetIcons.hpp"
#include "../files/RemoteTask.hpp"
#include "../files/SyncState.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Theme.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/NewDesignName.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/WindowStyle.hpp"
#include "../platform/NativeDialogs.hpp"
#include "DesignPreviews.hpp"
#include "FileTypeIcon.hpp"
#include "ProjectBrowserData.hpp"
#include "ProjectRowText.hpp"
#include "ProjectRowDrag.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

constexpr int kName = 0;
constexpr int kState = 1;
constexpr int kTypeRole = Qt::UserRole;
constexpr int kRootRole = Qt::UserRole + 1;
constexpr int kPathRole = Qt::UserRole + 2;
constexpr int kKeyRole = Qt::UserRole + 3;
constexpr int kTipRole = Qt::UserRole + 4;   // a project row's tooltip lines without its state
constexpr int kMarksRole = Qt::UserRole + 5; // the row's marks as the log shows them (RowMarks::logged)
constexpr int kDefaultWidth = 240;

// Show Previews (mitcad#7411): the slot of a design row's picture, 3:2, at
// this run's Icon size, and the room above and below it in the row.
constexpr int kPreviewRoom = 2;
QSize previewSlot() { return uiIconSize(72, 48); }
// The pictures' pixels: the slot on the screen of the most pixels, so that
// the panel floated onto another screen shows them as sharp there.
QSize previewPixels() {
  const double ratio = std::max(1.0, qGuiApp->devicePixelRatio());
  const QSize slot = previewSlot();
  return QSize(static_cast<int>(std::ceil(slot.width() * ratio)), static_cast<int>(std::ceil(slot.height() * ratio)));
}

const QString kSuffix = QStringLiteral(".mitcad");

// A design's name as the panel shows it: its file's name without .mitcad.
QString designName(const QString& path) { return designDisplayName(path); }

// The folder rows below `item` (RowType::Folder is `folderType`), parents
// before their children (mitcad#2619).
void collectFolders(const QTreeWidgetItem* item, int folderType, QVector<QTreeWidgetItem*>& found) {
  for (int i = 0; i < item->childCount(); ++i) {
    QTreeWidgetItem* child = item->child(i);
    if (child->data(kName, kTypeRole).toInt() == folderType) {
      found << child;
      collectFolders(child, folderType, found);
    }
  }
}

// What a name typed in place is for, as the log names it: for log lines
// only, as the name is marked (mitcad#7044).
QString namingWhat(bool isNew, bool folder, const QString& from) {
  if (isNew) {
    return folder ? QStringLiteral("new folder") : QStringLiteral("new design");
  }
  return QStringLiteral("rename of %1").arg(logname::file(from));
}

// Delete deletes; on macOS the delete key of the keyboard (Backspace) too.
bool isDeleteKey(int key) {
#ifdef Q_OS_MACOS
  return key == Qt::Key_Delete || key == Qt::Key_Backspace;
#else
  return key == Qt::Key_Delete;
#endif
}

// A project row's marks (mitcad#529): as the project indicator shows its
// state, the current project's remote as the remote work knows it, others'
// from their local refs.
RowMarks projectState(const ProjectRow& row, const ProjectIndicator::Remote* remote) {
  if (remote == nullptr) {
    // Another project: with what its background sync left (mitcad#2348).
    return backgroundMarks(row);
  }
  int ahead = row.ahead;
  int behind = row.behind;
  QString problem;
  bool conflict = false;
  if (remote != nullptr) {
    ahead = remote->ahead >= 0 ? remote->ahead : ahead;
    behind = remote->behind >= 0 ? remote->behind : behind;
    problem = remote->problem;
    conflict = remote->conflict;
  }
  RowMarks marks = projectMarks(row, ahead, behind, problem, conflict);
  if (remote != nullptr && row.kind == ProjectRow::Kind::Cloud) {
    // The current project's sync state in words in its tooltip
    // (mitcad#1895): sending, up to date with the last sync's time,
    // offline with the versions kept.
    SyncState state;
    state.ahead = ahead;
    state.behind = behind;
    state.problem = problem;
    state.busy = remote->busy;
    state.queued = remote->queued;
    state.conflict = conflict;
    state.lastDone = remote->lastDone;
    marks.full += QStringLiteral(" · ") + syncWords(state).text;
  }
  return marks;
}

RowMarks designState(const ProjectDesignRow& design) { return designMarks(design); }

// A design row's tooltip: its full name and path first (its name may be
// elided in the row, mitcad#529), its state in full words, then its
// version, changes and edit lock.
QString designTip(const QString& root, const ProjectDesignRow& design) {
  QStringList tip{designName(design.path), QDir::toNativeSeparators(QDir(root).filePath(design.path)),
                  designMarks(design).full};
  // Its preset as its file says (mitcad#3547), as the row's icon shows it.
  tip << (design.presetRead ? designPresetName(design.preset)
                            : ProjectsPanel::tr("Its preset could not be read from the file"));
  if (design.version > 0) {
    const QDateTime when = QDateTime::fromSecsSinceEpoch(design.versionTime).toLocalTime();
    tip << ProjectsPanel::tr("Version %1 (%2), saved %3 by %4")
               .arg(design.version)
               .arg(design.versionId, when.toString(QStringLiteral("yyyy-MM-dd HH:mm")), design.versionAuthor);
  } else {
    tip << ProjectsPanel::tr("No version recorded yet: Save records one");
  }
  if (design.recorded && design.changed) {
    tip << ProjectsPanel::tr("Changed since its latest version");
  }
  if (design.locked) {
    tip << (design.lockMine        ? ProjectsPanel::tr("You are editing it here")
            : design.lockSameOwner ? ProjectsPanel::tr("You are editing it in another window or on another computer")
                                   : ProjectsPanel::tr("%1 is editing it: it opens read-only").arg(design.lockOwner));
  }
  return tip.join(QLatin1Char('\n'));
}

// Another file's tooltip (mitcad#2204): its name and path, its state in
// full words, its size, and what records it.
QString fileTip(const QString& root, const ProjectFileRow& file) {
  QStringList tip{lastPart(file.path), QDir::toNativeSeparators(QDir(root).filePath(file.path)),
                  fileMarks(file).full,
                  ProjectsPanel::tr("Size: %1").arg(QLocale().formattedDataSize(file.size))};
  if (!file.recorded) {
    tip << ProjectsPanel::tr("No version holds it yet: Record Changes records one");
  } else if (file.changed) {
    tip << ProjectsPanel::tr("Changed since its latest version: Record Changes records it");
  }
  tip << ProjectsPanel::tr("Opens with the system's app");
  return tip.join(QLatin1Char('\n'));
}

// The local files of a drag from the file manager; empty when it holds
// anything else (mitcad#2204).
QStringList droppedFiles(const QMimeData* data) {
  QStringList paths;
  if (data == nullptr || !data->hasUrls()) {
    return paths;
  }
  for (const QUrl& url : data->urls()) {
    if (!url.isLocalFile()) {
      return {};
    }
    paths << url.toLocalFile();
  }
  return paths;
}

// A context menu whose entries are logged ("Context menu: A | B") for the
// UI tests, which choose entries by their place.
class LoggedMenu {
public:
  explicit LoggedMenu(QWidget* parent) : m_menu(parent) {}
  void add(const QString& icon, const QString& text, std::function<void()> call, const QString& tip = QString()) {
    QAction* action = m_menu.addAction(icon.isEmpty() ? QIcon() : themeIcon(icon), text);
    if (!tip.isEmpty()) {
      action->setToolTip(tip);
      m_menu.setToolTipsVisible(true);
    }
    QObject::connect(action, &QAction::triggered, &m_menu, std::move(call));
    m_entries << QString(text).remove(QLatin1Char('&'));
  }
  void separator() {
    if (!m_entries.isEmpty()) {
      m_menu.addSeparator();
    }
  }
  void exec(const QPoint& at) {
    if (m_entries.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Context menu: %1").arg(m_entries.join(QStringLiteral(" | ")));
    execMenu(&m_menu, at);
  }

private:
  QMenu m_menu;
  QStringList m_entries;
};

// The rows' cells (mitcad#529): a name that does not fit is elided in the
// middle, keeping its start and end (a rename's editor still gets the whole
// name); in the Docked panel the rows with their band (PanelRowDelegate).
class ProjectsRowDelegate : public PanelRowDelegate {
public:
  ProjectsRowDelegate(bool bands, QObject* parent) : PanelRowDelegate(parent), m_bands(bands) {}

  // The text a cell shows in `option` (its rectangle, the view's options),
  // as paint() draws it.
  QString shownText(const QStyleOptionViewItem& option, const QModelIndex& index) const {
    QStyleOptionViewItem cell = option;
    initStyleOption(&cell, index);
    return index.column() == kName ? elided(cell) : cell.text;
  }

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    if (m_bands) {
      paintPanelRowBand(painter, option, index);
    }
    QStyleOptionViewItem cell = m_bands ? panelRowOption(option) : option;
    initStyleOption(&cell, index);
    if (index.column() == kName) {
      cell.text = elided(cell);
    }
    hideEditedText(cell, index);
    // Status marks (especially the lock) must follow the selected text,
    // rather than keeping a dark outline over the system accent colour.
    if (index.column() == kState && (cell.state & QStyle::State_Selected) && !cell.icon.isNull()) {
      QPixmap mark = cell.icon.pixmap(cell.decorationSize, painter->device()->devicePixelRatioF());
      QPainter tint(&mark);
      tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
      tint.fillRect(mark.rect(), cell.palette.color(QPalette::HighlightedText));
      tint.end();
      cell.icon = QIcon();
      cell.icon.addPixmap(mark, QIcon::Normal);
      cell.icon.addPixmap(mark, QIcon::Selected);
    }
    cell.textElideMode = Qt::ElideMiddle;
    const QWidget* widget = cell.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    style->drawControl(QStyle::CE_ItemViewItem, &cell, painter, widget);
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = m_bands ? PanelRowDelegate::sizeHint(option, index) : QStyledItemDelegate::sizeHint(option, index);
    if (const QSize picture = index.data(NativePictureSizeRole).toSize(); picture.isValid()) {
      size.setHeight(std::max(size.height(), picture.height() + 2 * kPreviewRoom));
    }
    return size;
  }

protected:
  // A design row's picture in its own size (mitcad#7411), not the tree's
  // icon size.
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    PanelRowDelegate::initStyleOption(option, index);
    if (const QSize picture = index.data(NativePictureSizeRole).toSize(); picture.isValid()) {
      option->decorationSize = picture;
    }
  }

  // Its name editor stays a line high beside the picture.
  QRect editorRect(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QRect rect = PanelRowDelegate::editorRect(option, index);
    if (index.data(NativePictureSizeRole).toSize().isValid()) {
      const int height = std::min(rect.height(), option.fontMetrics.height() + 8);
      rect = QRect(rect.left(), rect.top() + (rect.height() - height) / 2, rect.width(), height);
    }
    return rect;
  }

private:
  // The cell's text elided in the middle to the room the style gives it
  // (its text rectangle less the margins it draws the text within).
  static QString elided(const QStyleOptionViewItem& cell) {
    const QWidget* widget = cell.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    const QRect room = style->subElementRect(QStyle::SE_ItemViewItemText, &cell, widget);
    const int margin = style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, widget) + 1;
    return elideMiddle(cell.text, cell.fontMetrics, room.width() - 2 * margin);
  }

  bool m_bands;
};

} // namespace

// ---------------------------------------------------------------------------
// The tree: keys, double-clicks and drags of rows

class ProjectsTreeWidget : public QTreeWidget {
public:
  explicit ProjectsTreeWidget(ProjectsPanel& panel) : QTreeWidget(&panel), m_panel(panel) {}
  ~ProjectsTreeWidget() override {
    if (m_overView) {
      QApplication::restoreOverrideCursor();
    }
  }

  QSize minimumSizeHint() const override { return dockedTreeMinimumSize(this, QTreeWidget::minimumSizeHint()); }

  bool editing() const { return state() == QAbstractItemView::EditingState; }
  bool dragging() const { return m_drag.dragging(); }

  // What an empty tree says (mitcad#2469, no project open): in the
  // placeholder text color at its top left, as an empty list says how to
  // fill it (docs/ui-conventions.md, mitcad#2083); "" none.
  void setEmptyText(const QString& text) {
    if (text != m_emptyText) {
      m_emptyText = text;
      viewport()->update();
    }
  }
  // Where that text goes, and the height it takes at the viewport's width.
  QRect emptyTextRect() const { return viewport()->rect().adjusted(kEmptyMargin, kEmptyMargin, -kEmptyMargin, 0); }
  int emptyTextHeight() const {
    if (m_emptyText.isEmpty()) {
      return 0;
    }
    const int width = std::max(viewport()->width() - 2 * kEmptyMargin, 120);
    return fontMetrics()
               .boundingRect(QRect(0, 0, width, 10000), Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, m_emptyText)
               .height() +
           2 * kEmptyMargin;
  }

  // The text a row's cell shows as it is painted (a name elided in the
  // middle, mitcad#529); "" for a row in a folded folder.
  QString shownText(QTreeWidgetItem* item, int column) const {
    const QModelIndex index = indexFromItem(item, column);
    const QRect rect = visualRect(index);
    if (!rect.isValid()) {
      return {};
    }
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = rect;
    if (const auto* delegate = dynamic_cast<const ProjectsRowDelegate*>(itemDelegate())) {
      return delegate->shownText(option, index);
    }
    return item->text(column);
  }

  // The height a row takes, laid out or not.
  int heightHint(const QTreeWidgetItem* item) const { return indexRowSizeHint(indexFromItem(item)); }

  bool cancelEdit() {
    if (!editing()) {
      return false;
    }
    if (QWidget* editor = indexWidget(currentIndex())) {
      closeEditor(editor, QAbstractItemDelegate::RevertModelCache);
    }
    return true;
  }

  // A row's name cell and back, for the AppKit presentation (mitcad#816).
  QModelIndex indexOf(const QTreeWidgetItem* item) const {
    return item == nullptr ? QModelIndex() : indexFromItem(item, kName);
  }
  QTreeWidgetItem* itemOf(const QModelIndex& index) const {
    return index.isValid() && index.model() == model() ? itemFromIndex(index) : nullptr;
  }

protected:
  // Every end of the name editor (Return, Esc, the focus elsewhere, and
  // another row made current, which takes the name without the delegate's
  // signal), told to the panel once the view is done with the editor; an
  // editor out of sight then is not taken (mitcad#1268).
  void closeEditor(QWidget* editor, QAbstractItemDelegate::EndEditHint hint) override {
    const bool hidden = editor == nullptr || !editor->isVisible() || !isVisible();
    QTreeWidget::closeEditor(editor, hint);
    m_panel.treeEditorClosed(hint != QAbstractItemDelegate::RevertModelCache, hidden);
  }

  void paintEvent(QPaintEvent* event) override {
    QTreeWidget::paintEvent(event);
    if (topLevelItemCount() == 0 && !m_emptyText.isEmpty()) {
      QPainter painter(viewport());
      painter.setPen(themeColor(quietTextRole(), palette()));
      painter.drawText(emptyTextRect(), Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, m_emptyText);
    }
  }

  bool event(QEvent* event) override {
    // A modal window that took the release (WindowBlocked, as
    // TimelineHistoryList::event has it) or the window no longer active:
    // the drag ends without a drop, and the copy cursor over the 3D view
    // goes with it instead of staying over the whole application
    // (mitcad#2527).
    if (event->type() == QEvent::WindowBlocked || event->type() == QEvent::WindowDeactivate) {
      endDrag();
    }
    // The panel's keys before the window's shortcuts (Return confirms a
    // command there, Delete deletes in a sketch).
    if (event->type() == QEvent::ShortcutOverride && !editing() && currentItem() != nullptr) {
      const auto* key = static_cast<QKeyEvent*>(event);
      const bool plain = (key->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
      if (plain && (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter || key->key() == Qt::Key_F2 ||
                    isDeleteKey(key->key()))) {
        event->accept();
        return true;
      }
    }
    return QTreeWidget::event(event);
  }

  void keyPressEvent(QKeyEvent* event) override {
    // F2, Delete and Return on the current row (the AppKit outline's too).
    if (m_panel.treeKey(event->key())) {
      return;
    }
    QTreeWidget::keyPressEvent(event);
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    QTreeWidgetItem* item = itemAt(event->position().toPoint());
    // A design opens here, another file with the system's app (mitcad#2204).
    if (item != nullptr && event->button() == Qt::LeftButton &&
        (m_panel.typeOf(item) == ProjectsPanel::RowType::Design ||
         m_panel.typeOf(item) == ProjectsPanel::RowType::File)) {
      setCurrentItem(item);
      m_panel.openCurrent();
      return;
    }
    // A Cloud project: its settings (mitcad#152) instead of expanding the
    // row.
    if (item != nullptr && event->button() == Qt::LeftButton && m_panel.settingsOnDoubleClick(item)) {
      return;
    }
    QTreeWidget::mouseDoubleClickEvent(event);
  }

  // A drag of a design or a folder onto a folder, a project or a design
  // (its folder) of the same project moves it there, a design's onto
  // another project too (mitcad#6695). Done here rather than
  // with the system's drag and drop: the tree keeps the mouse while its
  // button is down. A design dragged out of the panel onto the 3D view is
  // inserted there as a component (mitcad#2428): the cursor says a drop
  // inserts while it is over the view.
  void mousePressEvent(QMouseEvent* event) override {
    setOverView(false);
    m_drag.clear();
    m_pressedInSelection = QPersistentModelIndex();
    if (event->button() == Qt::LeftButton && !editing()) {
      const QPoint pressed = event->position().toPoint();
      QTreeWidgetItem* item = itemAt(pressed);
      const ProjectsPanel::RowType type = m_panel.typeOf(item);
      if (item != nullptr && (type == ProjectsPanel::RowType::Design || type == ProjectsPanel::RowType::Folder ||
                              type == ProjectsPanel::RowType::File)) {
        m_drag.press(indexFromItem(item), pressed);
      }
      // A press without keys on one of several selected designs
      // (mitcad#5418) keeps them selected, so that a drag onto the 3D view
      // takes them all; a release without a drag then selects that row
      // alone, as a click does.
      if (item != nullptr && type == ProjectsPanel::RowType::Design && item->isSelected() &&
          (event->modifiers() & (Qt::ControlModifier | Qt::ShiftModifier | Qt::MetaModifier)) == 0 &&
          m_panel.selectedDesigns().size() > 1) {
        m_pressedInSelection = indexFromItem(item);
        selectionModel()->setCurrentIndex(m_pressedInSelection, QItemSelectionModel::NoUpdate);
        return;
      }
    }
    QTreeWidget::mousePressEvent(event);
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    if (m_drag.item().isValid() && (event->buttons() & Qt::LeftButton) != 0) {
      const QPoint at = event->position().toPoint();
      const bool wasDragging = m_drag.dragging();
      if (m_drag.move(at, QApplication::startDragDistance())) {
        if (!wasDragging) {
          qInfo().noquote() << QStringLiteral("Projects panel: dragging %1")
                                  .arg(loggedRowKey(m_panel.keyOf(itemFromIndex(m_drag.item()))));
        }
        // Out of the rows over the 3D view: a design is inserted there.
        if (onView(event)) {
          setOver(nullptr);
          setOverView(true);
          return;
        }
        setOverView(false);
        setOver(itemAt(at));
        return;
      }
    }
    // A move with the left button down never selects rows (mitcad#6692):
    // Qt's own drag selection would start with the few pixels before a
    // row's drag does, and stay on after it, as that drag's release is not
    // the view's; the next plain click then selected every row between the
    // two. Several designs are selected with Ctrl+click and Shift+click.
    if ((event->buttons() & Qt::LeftButton) != 0) {
      return;
    }
    QTreeWidget::mouseMoveEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    const QPersistentModelIndex pressedInSelection = m_pressedInSelection;
    m_pressedInSelection = QPersistentModelIndex();
    if (m_drag.dragging()) {
      QTreeWidgetItem* dragged = itemFromIndex(m_drag.item());
      QTreeWidgetItem* over = itemAt(event->position().toPoint());
      const bool viewDrop = onView(event);
      setOver(nullptr);
      setOverView(false);
      unsetCursor();
      m_drag.clear();
      if (event->button() == Qt::LeftButton) {
        if (viewDrop) {
          m_panel.droppedOnView(dragged, event->globalPosition().toPoint());
        } else {
          m_panel.dropped(dragged, over);
        }
      }
      m_panel.applyWaitingRows();
      return;
    }
    setOverView(false);
    m_drag.clear();
    unsetCursor();
    if (pressedInSelection.isValid()) {
      // A click on one of several selected designs: that one alone.
      if (event->button() == Qt::LeftButton) {
        selectionModel()->setCurrentIndex(pressedInSelection,
                                          QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
      }
      return;
    }
    QTreeWidget::mouseReleaseEvent(event);
  }

  void hideEvent(QHideEvent* event) override {
    setOverView(false);
    QTreeWidget::hideEvent(event);
  }

  // Files dragged from the file manager onto a project or folder row are
  // copied there (mitcad#2204); not onto other rows, and nothing but local
  // files.
  void dragEnterEvent(QDragEnterEvent* event) override {
    if (droppedFiles(event->mimeData()).isEmpty()) {
      event->ignore();
      return;
    }
    // Taken here, so that the moves below decide row by row.
    event->setDropAction(Qt::CopyAction);
    event->accept();
  }

  void dragMoveEvent(QDragMoveEvent* event) override {
    QTreeWidgetItem* over = itemAt(event->position().toPoint());
    if (droppedFiles(event->mimeData()).isEmpty() || !m_panel.fileDropTarget(over, nullptr)) {
      setFileOver(nullptr);
      event->ignore();
      return;
    }
    setFileOver(over);
    event->setDropAction(Qt::CopyAction);
    event->accept();
  }

  void dragLeaveEvent(QDragLeaveEvent* event) override {
    setFileOver(nullptr);
    event->accept();
  }

  void dropEvent(QDropEvent* event) override {
    setFileOver(nullptr);
    QTreeWidgetItem* over = itemAt(event->position().toPoint());
    const QStringList paths = droppedFiles(event->mimeData());
    if (paths.isEmpty() || !m_panel.fileDropTarget(over, nullptr)) {
      event->ignore();
      return;
    }
    event->setDropAction(Qt::CopyAction);
    event->accept();
    m_panel.filesDropped(over, paths);
  }

private:
  // A press or a drag dropped without its release (event); logged for a
  // drag.
  void endDrag() {
    const bool dragging = m_drag.dragging();
    setOver(nullptr);
    setOverView(false);
    m_drag.clear();
    if (!dragging) {
      return;
    }
    unsetCursor();
    qInfo().noquote() << QStringLiteral("Projects panel: drag ended without a drop");
    m_panel.applyWaitingRows();
  }

  // The dragged row is a design, the pointer is outside the rows, and the
  // 3D view is under it (mitcad#2428).
  bool onView(const QMouseEvent* event) const {
    if (!m_drag.dragging() || viewport()->rect().contains(event->position().toPoint())) {
      return false;
    }
    return m_panel.viewTakes(itemFromIndex(m_drag.item()), event->globalPosition().toPoint());
  }

  // The cursor over the 3D view: a drop inserts (the application's, as the
  // tree has the mouse but not the pointer's place), and the hint says how
  // many designs (mitcad#6692). Logged once per visit.
  void setOverView(bool over) {
    if (over == m_overView) {
      return;
    }
    m_overView = over;
    if (over) {
      QApplication::setOverrideCursor(Qt::DragCopyCursor);
      qInfo().noquote() << QStringLiteral("Projects panel: dragging %1 over the 3D view")
                               .arg(loggedRowKey(m_panel.keyOf(itemFromIndex(m_drag.item()))));
      m_panel.showDropHint(itemFromIndex(m_drag.item()));
    } else {
      QApplication::restoreOverrideCursor();
      m_panel.showDropHint(nullptr);
    }
  }

  // The row files from the file manager would go into, highlighted as a
  // row's drag highlights its target.
  void setFileOver(QTreeWidgetItem* item) {
    QTreeWidgetItem* over = itemFromIndex(m_fileOver);
    if (item == over) {
      return;
    }
    for (int column = 0; over != nullptr && column < columnCount(); ++column) {
      over->setData(column, Qt::BackgroundRole, QVariant());
    }
    m_fileOver = item != nullptr ? QPersistentModelIndex(indexFromItem(item)) : QPersistentModelIndex();
    if (item != nullptr) {
      QColor color = palette().color(QPalette::Highlight);
      color.setAlpha(80);
      for (int column = 0; column < columnCount(); ++column) {
        item->setBackground(column, color);
      }
    }
  }

  void setOver(QTreeWidgetItem* item) {
    QTreeWidgetItem* over = itemFromIndex(m_over);
    if (item == over) {
      return;
    }
    if (over != nullptr) {
      for (int column = 0; column < columnCount(); ++column) {
        over->setData(column, Qt::BackgroundRole, QVariant());
      }
    }
    m_over = QPersistentModelIndex();
    QString folder;
    if (item != nullptr && m_panel.dropTarget(itemFromIndex(m_drag.item()), item, &folder)) {
      m_over = indexFromItem(item);
      QColor color = palette().color(QPalette::Highlight);
      color.setAlpha(80);
      for (int column = 0; column < columnCount(); ++column) {
        item->setBackground(column, color);
      }
      setCursor(Qt::DragMoveCursor);
    } else if (m_drag.dragging()) {
      setCursor(Qt::ForbiddenCursor);
    }
  }

  static constexpr int kEmptyMargin = 6;
  ProjectsPanel& m_panel;
  QString m_emptyText;
  ProjectRowDrag m_drag;
  QPersistentModelIndex m_over;
  QPersistentModelIndex m_fileOver; // files from the file manager go here (mitcad#2204)
  bool m_overView = false;          // a design dragged over the 3D view (mitcad#2428)
  // The design pressed among several selected ones (mitcad#5418), until
  // the release.
  QPersistentModelIndex m_pressedInSelection;
};

// ---------------------------------------------------------------------------
// The panel

ProjectsPanel::ProjectsPanel(Host host, QWidget* parent) : QWidget(parent), m_host(std::move(host)) {
  setProperty("nativeCompactPanel", true);
  setObjectName(QStringLiteral("projectsPanel"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(2);
  m_toolbar = new QToolBar(this);
  m_toolbar->setObjectName(QStringLiteral("projectsToolbar"));
  m_toolbar->setIconSize(uiIconSize(16, 16));
  m_toolbar->setToolButtonStyle(Qt::ToolButtonIconOnly);
  layout->addWidget(m_toolbar);
  m_tree = new ProjectsTreeWidget(*this);
  m_tree->setObjectName(QStringLiteral("projectsTree"));
  m_tree->setProperty("nativeSourceList", true);
  layout->addWidget(m_tree, 1);
  m_tree->setColumnCount(2);
  m_tree->setHeaderHidden(true);
  m_tree->header()->setStretchLastSection(false);
  m_tree->header()->setSectionResizeMode(kName, QHeaderView::Stretch);
  m_tree->header()->setSectionResizeMode(kState, QHeaderView::ResizeToContents);
  // The status marks follow a selected row's text natively too (mitcad#1080).
  m_tree->setProperty(NativeSelectedIconTintProperty, QVariantList{kState});
  // Several designs with Ctrl+click and Shift+click (mitcad#5418), which a
  // drag onto the 3D view inserts together; any other row alone
  // (limitSelection).
  m_tree->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tree->setContextMenuPolicy(Qt::CustomContextMenu);
  m_tree->setUniformRowHeights(true);
  m_tree->setIconSize(uiIconSize(16, 16));
  // The Browser's indentation per level, so that a narrow panel's nested
  // rows do not drift to the right (mitcad#393).
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setExpandsOnDoubleClick(true);
  // Only a click gives the tree the keyboard, so that the view keeps the
  // single-letter shortcuts.
  m_tree->setFocusPolicy(Qt::ClickFocus);
  // Files from the file manager dropped onto a project or folder row
  // (mitcad#2204); the rows' own drags are the tree's mouse events.
  m_tree->setAcceptDrops(true);
  m_tree->viewport()->setAcceptDrops(true);
  // The names get the width (mitcad#529): one line per row, a name that
  // does not fit elided in the middle (the delegate), the state as compact
  // marks; no horizontal scrolling, also for deep trees, whose levels
  // indent little (mitcad#393): the panel's width is dragged instead.
  m_tree->setTextElideMode(Qt::ElideMiddle);
  m_tree->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  setMinimumWidth(160);
  if (chromeStyle() == ChromeStyle::Floating) {
    // Inside a card: the card's material shows through.
    m_toolbar->setStyleSheet(QStringLiteral("QToolBar { background: transparent; border: none; }"));
    m_tree->setItemDelegate(new ProjectsRowDelegate(false, m_tree));
    m_tree->setFrameShape(QFrame::NoFrame);
    m_tree->setAttribute(Qt::WA_MacShowFocusRect, false);
    QPalette palette = m_tree->palette();
    for (const QPalette::ColorRole role : {QPalette::Base, QPalette::AlternateBase}) {
      palette.setColor(role, Qt::transparent);
    }
    m_tree->setPalette(palette);
    m_tree->viewport()->setAutoFillBackground(false);
  } else {
    // On the Docked panel's surface, rows with the panels' height and
    // highlight (mitcad#251); before the editor's signal is connected below.
    m_tree->setItemDelegate(new ProjectsRowDelegate(true, m_tree));
    stylePanelTree(m_tree);
  }
  // A drag of the Docked panel's edge rests: its width is remembered.
  m_widthTimer = new QTimer(this);
  m_widthTimer->setSingleShot(true);
  m_widthTimer->setInterval(400);
  connect(m_widthTimer, &QTimer::timeout, this, [this] {
    if (m_container != nullptr) {
      emit dockWidthChosen(m_container->width());
    }
  });

  const auto action = [this](const char* icon, const QString& text, const QString& tip, auto run) {
    QAction* made = m_toolbar->addAction(themeIcon(QString::fromLatin1(icon)), text);
    made->setToolTip(tip);
    connect(made, &QAction::triggered, this, run);
    return made;
  };
  QAction* newProject = action("add", tr("New Project"), tr("New Project: Local, Git or MitCad Cloud"), [this] {
    emit commandRequested(QStringLiteral("file.new_project"));
  });
  newProject->setObjectName(QStringLiteral("projectsNewProject"));
  m_newDesign = action("new-design", tr("New Design"),
                       tr("New Design: a design in the selected project folder, named here"), [this] {
    QString root = selectedRoot();
    if (root.isEmpty() && m_host.currentRoot) {
      root = m_host.currentRoot();
    }
    if (!root.isEmpty()) {
      startNewDesign(root, sameRoot(root, selectedRoot()) ? selectedFolder() : QString());
    }
  });
  m_newDesign->setObjectName(QStringLiteral("projectsNewDesign"));
  m_newFolder = action("folder", tr("New Folder"), tr("A new folder in the selected folder, named here"), [this] {
    QString root = selectedRoot();
    if (root.isEmpty() && m_host.currentRoot) {
      root = m_host.currentRoot();
    }
    if (!root.isEmpty()) {
      startNewFolder(root, sameRoot(root, selectedRoot()) ? selectedFolder() : QString());
    }
  });
  m_newFolder->setObjectName(QStringLiteral("projectsNewFolder"));
  // Rename has no button (a crowded toolbar): F2 and the rows' context menu.
  m_delete = action("delete", tr("Delete"),
                    //: %1 a key's name: "… the history keeps it (Del)".
                    tr("Deletes the selected design, file or folder as a new version: the history keeps it (%1)")
                        .arg(QKeySequence(Qt::Key_Delete).toString(QKeySequence::NativeText)),
                    [this] { deleteCurrent(); });
  m_delete->setObjectName(QStringLiteral("projectsDelete"));
  m_history = action("version-history", tr("Version History"), tr("The selected design's versions"), [this] {
    QTreeWidgetItem* item = m_tree->currentItem();
    if (typeOf(item) == RowType::Design) {
      emit versionHistoryRequested(rootOf(item), pathOf(item));
    }
  });
  m_sync = action("sync", tr("Sync Now"), tr("Takes the project's newer versions and sends yours"), [this] {
    if (!selectedRoot().isEmpty()) {
      emit syncRequested(selectedRoot());
    }
  });
  m_settings = action("settings", tr("Project Settings…"), tr("The selected project's settings"), [this] {
    // The project of the selected row: the project itself, a folder or a
    // design in it (mitcad#153).
    QTreeWidgetItem* item = m_tree->currentItem();
    const QString root = settingsRoot(item);
    qInfo().noquote() << QStringLiteral("Projects panel: settings of %1%2")
                             .arg(root.isEmpty() ? QStringLiteral("no project") : logname::file(root),
                                  item == nullptr ? QString()
                                                  : QStringLiteral(" (%1 selected)").arg(loggedRowKey(keyOf(item))));
    if (!root.isEmpty()) {
      emit projectSettingsRequested(root);
    }
  });
  auto* more = new QMenu(this);
  const auto entry = [this, more](const char* icon, const QString& text, auto run) {
    QAction* made = more->addAction(icon == nullptr ? QIcon() : themeIcon(QString::fromLatin1(icon)), text);
    connect(made, &QAction::triggered, this, run);
    return made;
  };
  entry("new-project", tr("New Project…"), [this] { emit commandRequested(QStringLiteral("file.new_project")); });
  entry("remote-open", tr("Open from Git…"), [this] { emit commandRequested(QStringLiteral("file.open_remote")); });
  entry("folder", tr("Add Existing Project Folder…"), [this] { emit addFolderRequested(); });
  more->addSeparator();
  // Other files (mitcad#2204): into the selected project or folder, and the
  // changes of the selected file or of the files in the selected folder.
  QAction* addFiles = entry("add", tr("Add Files…"), [this] {
    QTreeWidgetItem* item = m_tree->currentItem();
    if (!settingsRoot(item).isEmpty()) {
      qInfo().noquote() << QStringLiteral("Projects panel: add files to %1").arg(loggedRowKey(keyOf(item)));
      emit addFilesRequested(rootOf(item), folderFor(item), {});
    }
  });
  QAction* record = entry(nullptr, tr("Record Changes"), [this] {
    QTreeWidgetItem* item = m_tree->currentItem();
    const QString path = typeOf(item) == RowType::File ? pathOf(item) : folderFor(item);
    if (!settingsRoot(item).isEmpty()) {
      qInfo().noquote() << QStringLiteral("Projects panel: record the changes of %1").arg(loggedRowKey(keyOf(item)));
      emit recordRequested(rootOf(item), path);
    }
  });
  QAction* show = entry(nullptr, tr("Show in Folder"), [this] {
    QTreeWidgetItem* item = m_tree->currentItem();
    if (!rootOf(item).isEmpty()) {
      emit showInFolderRequested(QDir(rootOf(item)).filePath(folderFor(item)));
    }
  });
  // Remove from List is the Start page's (mitcad#2469): the panel lists
  // the open projects only. Remove Project... (mitcad#1562): the selected
  // project's folder stops being a project.
  QAction* removeEntry = entry(nullptr, tr("Remove Project…"), [this] {
    QTreeWidgetItem* item = m_tree->currentItem();
    if (typeOf(item) == RowType::Project) {
      emit removeProjectRequested(rootOf(item));
    }
  });
  // The designs' saved previews in their rows (mitcad#7411).
  more->addSeparator();
  m_showPreviews = ProjectsSettings::load().previews;
  m_previews = new DesignPreviews([this](const QStringList& designs) { previewsFound(designs); }, this);
  m_previewsAction = more->addAction(tr("Show Previews"));
  m_previewsAction->setObjectName(QStringLiteral("projectsShowPreviews"));
  m_previewsAction->setCheckable(true);
  m_previewsAction->setChecked(m_showPreviews);
  connect(m_previewsAction, &QAction::triggered, this, [this](bool on) { setShowPreviews(on); });
  if (m_showPreviews) {
    qInfo().noquote() << QStringLiteral("Projects panel: previews on (remembered)");
  }
  connect(more, &QMenu::aboutToShow, this, [this, show, removeEntry, addFiles, record] {
    m_previewsAction->setChecked(m_showPreviews);
    QTreeWidgetItem* item = m_tree->currentItem();
    addFiles->setEnabled(!settingsRoot(item).isEmpty());
    const QString changesAt = typeOf(item) == RowType::File ? pathOf(item) : folderFor(item);
    record->setEnabled(!settingsRoot(item).isEmpty() && hasFileChanges(rootOf(item), changesAt));
    show->setEnabled(!rootOf(item).isEmpty() && project(rootOf(item)) != nullptr &&
                     project(rootOf(item))->kind != ProjectRow::Kind::Missing);
    const ProjectRow* row = typeOf(item) == RowType::Project ? project(rootOf(item)) : nullptr;
    removeEntry->setEnabled(row != nullptr && row->kind != ProjectRow::Kind::Missing &&
                            row->kind != ProjectRow::Kind::Unreadable);
  });
  m_more = m_toolbar->addAction(themeIcon(QStringLiteral("new-project")), tr("Projects"));
  m_more->setToolTip(
      tr("New, open or add a project; Add Files, Record Changes, Show in Folder, Remove Project, Show Previews"));
  m_more->setMenu(more);
  if (auto* button = qobject_cast<QToolButton*>(m_toolbar->widgetForAction(m_more))) {
    button->setPopupMode(QToolButton::InstantPopup);
  }
  for (QAction* each : m_toolbar->actions()) {
    if (QWidget* button = m_toolbar->widgetForAction(each)) {
      button->setFocusPolicy(Qt::NoFocus);
      button->setAccessibleName(each->text());
    }
  }

  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* item) {
    if (m_building) {
      return;
    }
    updateActions();
    const QString key = keyOf(item);
    if (!key.isEmpty() && key != m_loggedSelection) {
      m_loggedSelection = key;
      qInfo().noquote() << QStringLiteral("Projects panel selected %1").arg(loggedRowKey(key));
    }
  });
  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, &ProjectsPanel::limitSelection);
  connect(m_tree, &QTreeWidget::customContextMenuRequested, this, &ProjectsPanel::contextMenu);
  // Qt's subclass handles pointer activation itself. AppKit dispatches
  // the model-view signal instead, using the same project/design actions.
  connect(m_tree, &QTreeView::activated, this, [this] {
    if (m_nativePresented && !settingsOnDoubleClick(m_tree->currentItem())) openCurrent();
  });
  const auto remember = [this](QTreeWidgetItem* item, bool expanded) {
    if (!m_building) {
      // A folder's state is kept on this computer (mitcad#2619); Collapse
      // All keeps its folds at once.
      if (typeOf(item) == RowType::Folder) {
        if (!m_folding) {
          keepFold(item, !expanded);
        }
      } else {
        m_expanded.insert(keyOf(item), expanded);
      }
      if (!m_folding) {
        logFolders();
      }
      emit contentHeightChanged();
      scheduleLayoutLog();
    }
  };
  connect(m_tree, &QTreeWidget::itemExpanded, this, [remember](QTreeWidgetItem* item) { remember(item, true); });
  connect(m_tree, &QTreeWidget::itemCollapsed, this, [remember](QTreeWidgetItem* item) { remember(item, false); });
  connect(m_tree->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { scheduleLayoutLog(); });
  // The end of a name typed in place: ProjectsTreeWidget::closeEditor.
  updateActions();
}

ProjectsPanel::~ProjectsPanel() = default;

QSize ProjectsPanel::sizeHint() const { return QSize(kDefaultWidth, QWidget::sizeHint().height()); }

void ProjectsPanel::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  refresh();
  scheduleLayoutLog();
}

void ProjectsPanel::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  // Not when the system hides the window (minimized): it comes back as it
  // was. The AppKit presentation keeps this widget hidden throughout.
  if (event->spontaneous() || m_nativePresented) {
    return;
  }
  if (m_isEditing && !m_nativeEditing) {
    qInfo().noquote() << QStringLiteral("Projects panel: hidden under the name editor: the name is not taken");
    cancelEditing();
  } else if (m_hasPending) {
    m_hasPending = false;
    qInfo().noquote() << QStringLiteral("Projects panel: hidden before the name was asked: nothing to name");
    scheduleNamingEnd();
  }
}

void ProjectsPanel::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  scheduleLayoutLog();
  // The words of an empty panel wrap at its width (mitcad#2469): the card
  // as high as they.
  if (m_rows.isEmpty() && event->size().width() != event->oldSize().width()) {
    emit contentHeightChanged();
  }
}

bool ProjectsPanel::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::Move || event->type() == QEvent::Resize || event->type() == QEvent::Show) {
    scheduleLayoutLog();
  }
  // The dock resized while the left button is held: a drag of its edge
  // (the window's own layout resizes it without), remembered once it rests.
  if (event->type() == QEvent::Resize && watched == m_container.data() &&
      qobject_cast<QDockWidget*>(m_container.data()) != nullptr && m_container->isVisible() &&
      (QGuiApplication::mouseButtons() & Qt::LeftButton) != 0) {
    m_widthTimer->start();
  }
  return QWidget::eventFilter(watched, event);
}

void ProjectsPanel::watchContainer(QWidget* container) {
  m_container = container;
  if (container != nullptr) {
    container->installEventFilter(this);
  }
}

// ---------------------------------------------------------------------------
// Reading

void ProjectsPanel::setNativePresented(bool shown) {
  m_nativePresented = shown;
  if (shown) refresh();
}

void ProjectsPanel::refresh() {
  if (!isVisible() && !m_nativePresented) {
    return; // read when shown
  }
  if (m_task != nullptr) {
    m_readAgain = true;
    return;
  }
  startRead();
}

void ProjectsPanel::entryMoved(const QString& root, const QString& from, const QString& to) {
  if (m_task != nullptr) {
    m_moves.append(Move{root, from, to}); // the read under way may have begun before it
  }
  // The folds first, also while the rows wait: the rows built again with the
  // new paths have a folded folder folded, so what is below it keeps its place.
  ProjectFolds kept = ProjectFolds::load();
  if (kept.moveBranch(root, from, to)) {
    kept.save();
  }
  if (rowsHeld()) {
    // Not under the name being typed or the row being dragged.
    if (!m_rowsWaiting) {
      m_waitingRows = m_rows;
      m_rowsWaiting = true;
    }
    applyMove(m_waitingRows, {root, from, to});
    return;
  }
  if (!applyMove(m_rows, {root, from, to})) {
    return;
  }
  // The rows' keys first: the rows built again find the selection by them.
  const QString key = keyOf(projectItem(root));
  const QString below = from + QLatin1Char('/');
  m_building = true;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const QString path = pathOf(*it);
    if (sameRoot(rootOf(*it), root) && (path == from || path.startsWith(below))) {
      (*it)->setData(kName, kKeyRole,
                     QStringLiteral("%1/%2%3").arg(key, to + path.mid(from.size()),
                                                   typeOf(*it) == RowType::Folder ? QStringLiteral("/") : QString()));
    }
  }
  rebuild();
}

bool ProjectsPanel::applyMove(QVector<ProjectRow>& rows, const Move& move) {
  bool listed = false;
  for (ProjectRow& row : rows) {
    listed = (sameRoot(row.root, move.root) && moveEntry(row, move.from, move.to)) || listed;
  }
  return listed;
}

void ProjectsPanel::startRead() {
  m_moves.clear();
  // The open projects only (mitcad#2469), in the order they were opened:
  // not the remembered ones (ProjectsSettings) nor the projects folder's.
  const QStringList open = m_host.openProjects ? m_host.openProjects() : QStringList();
  if (open.isEmpty()) {
    // None open: nothing to read.
    const QVector<ProjectRow> none;
    if (rowsHeld()) {
      m_waitingRows = none;
      m_rowsWaiting = true;
    } else {
      m_rows = none;
      rebuild();
    }
    return;
  }
  const QString session = m_host.session ? m_host.session() : QString();
  // A panel without rows yet says that it reads them while it does
  // (mitcad#5372), as the Project Browser and the Project Picker do; the
  // rows read replace the words. The Project Browser's text, translated
  // once.
  if (m_tree->topLevelItemCount() == 0) {
    m_tree->setEmptyText(QCoreApplication::translate("ProjectBrowser", "Reading the projects…"));
  }
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("project_tree"),
      [open, session](const SyncControl&) { return readProjects(open, QString(), QStringList(), session); }, this);
  m_task = task;
  connect(task, &RemoteTask::finished, this, [this, task] { readFinished(task); });
  task->start();
}

void ProjectsPanel::readFinished(RemoteTask* task) {
  if (task != m_task) {
    return;
  }
  m_task = nullptr;
  const QJsonObject answer = task->answer();
  task->deleteLater();
  if (answer.contains(QStringLiteral("error"))) {
    qWarning().noquote() << QStringLiteral("Projects panel: the projects could not be read: %1")
                                .arg(logname::text(answer.value(QStringLiteral("error"))
                                                       .toObject()
                                                       .value(QStringLiteral("message"))
                                                       .toString()));
  }
  QVector<ProjectRow> rows = projectRows(answer);
  // Renamed or moved since the read began: it may have the old paths.
  for (const Move& move : std::as_const(m_moves)) {
    applyMove(rows, move);
  }
  if (rowsHeld()) {
    // Not under the name being typed or the row being dragged.
    m_waitingRows = rows;
    m_rowsWaiting = true;
  } else {
    m_rows = rows;
    rebuild();
  }
  if (m_readAgain) {
    m_readAgain = false;
    startRead();
  }
}

bool ProjectsPanel::rowsHeld() const { return m_isEditing || m_tree->dragging() || m_nativeDragging; }

void ProjectsPanel::applyWaitingRows() {
  if (m_marksWaiting && !m_isEditing) {
    // Marks that changed under the AppKit name editor (mitcad#816); a
    // rebuild below applies them too.
    m_marksWaiting = false;
    if (!m_rowsWaiting || rowsHeld()) {
      applyMarks();
    }
  }
  if (m_previewsWaiting && !m_rowsWaiting) {
    applyPreviews(); // waits on while the rows are held
  }
  if (!m_rowsWaiting || rowsHeld()) {
    return;
  }
  m_rowsWaiting = false;
  m_rows = m_waitingRows;
  m_waitingRows.clear();
  rebuild();
}

void ProjectsPanel::rebuild() {
  // Its time on the UI thread, with the steps' timing (mitcad#5372).
  ScopedTiming timing("projects panel rows");
  const QString selected = keyOf(m_tree->currentItem());
  // The other designs selected with it (mitcad#5418), selected again.
  QStringList alsoSelected;
  for (const QTreeWidgetItem* design : selectedDesigns()) {
    if (design != m_tree->currentItem()) {
      alsoSelected << keyOf(design);
    }
  }
  const int scroll = m_tree->verticalScrollBar()->value();
  const QString current = m_host.currentRoot ? m_host.currentRoot() : QString();
  // The folds as kept (another window's panel may have changed them).
  m_folds = ProjectFolds::load();
  // Show Previews likewise (mitcad#7411): the rows are built with it.
  m_showPreviews = ProjectsSettings::load().previews;
  m_previewsWaiting = false;
  m_tree->setUniformRowHeights(!m_showPreviews);
  m_building = true;
  m_tree->clear();
  m_messageItem = nullptr; // not there while a name is typed (the rows wait)
  // The projects at the top, nothing above them (mitcad#173), in the order
  // they were opened (mitcad#2469: readProjects keeps the open projects'
  // order).
  for (const ProjectRow& row : std::as_const(m_rows)) {
    QTreeWidgetItem* projectRow = addProjectRow(row, projectKeyOf(row));
    const bool open = m_revealed.contains(row.root) || sameRoot(row.root, current);
    projectRow->setExpanded(m_expanded.value(keyOf(projectRow), open));
  }
  // No project open (mitcad#2469): the tree says so, and how to open one.
  const QString empty = m_rows.isEmpty() ? tr("No project is open. Open a project's design, or a project with Open "
                                              "Project or from the Start page, and it is listed here.")
                                         : QString();
  m_tree->setEmptyText(empty);
  if (empty != m_loggedEmpty) {
    m_loggedEmpty = empty;
    if (!empty.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Projects panel: no project open: %1").arg(empty);
    }
  }
  // Folds of folders that are gone are dropped (mitcad#2619); only for
  // projects read whole (a missing or unreadable one lists no folders).
  bool foldsChanged = false;
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    QTreeWidgetItem* projectRow = m_tree->topLevelItem(i);
    const ProjectRow* row = project(rootOf(projectRow));
    if (row == nullptr || (row->kind != ProjectRow::Kind::Local && row->kind != ProjectRow::Kind::Cloud)) {
      continue;
    }
    QVector<QTreeWidgetItem*> folders;
    collectFolders(projectRow, static_cast<int>(RowType::Folder), folders);
    QStringList paths;
    for (const QTreeWidgetItem* folder : std::as_const(folders)) {
      paths << pathOf(folder);
    }
    foldsChanged = m_folds.keepOnly(row->root, paths) || foldsChanged;
  }
  if (foldsChanged) {
    m_folds.save();
  }
  QTreeWidgetItem* select = nullptr;
  if (!m_reveal.isEmpty()) {
    select = projectItem(m_reveal);
    if (select != nullptr) {
      m_reveal.clear();
      for (QTreeWidgetItem* up = select->parent(); up != nullptr; up = up->parent()) {
        up->setExpanded(true);
      }
      select->setExpanded(true);
    }
  }
  if (select == nullptr && !selected.isEmpty()) {
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      if (keyOf(*it) == selected) {
        select = *it;
        break;
      }
    }
  }
  if (select != nullptr) {
    m_tree->setCurrentItem(select);
    if (keyOf(select) == selected && typeOf(select) == RowType::Design && !alsoSelected.isEmpty()) {
      for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
        if (typeOf(*it) == RowType::Design && alsoSelected.contains(keyOf(*it))) {
          (*it)->setSelected(true);
        }
      }
    }
  }
  m_tree->verticalScrollBar()->setValue(scroll);
  if (select != nullptr && keyOf(select) != selected) {
    m_tree->scrollToItem(select);
  }
  m_building = false;
  if (select != nullptr && keyOf(select) != m_loggedSelection) {
    m_loggedSelection = keyOf(select);
    qInfo().noquote() << QStringLiteral("Projects panel selected %1").arg(loggedRowKey(m_loggedSelection));
  }
  applyMarks();
  updateActions();
  lookForPreviews();
  // Each read logs the folders' state again (the UI tests look after a
  // refresh and a restart, mitcad#2619).
  m_loggedFolders.clear();
  logFolders();
  emit contentHeightChanged();
  scheduleLayoutLog();
  if (m_hasPending) {
    m_hasPending = false;
    if (folderItem(m_pending.root, m_pending.parent) != nullptr) {
      startNew(m_pending.folder, m_pending.root, m_pending.parent, m_pending.preset);
    } else {
      qInfo().noquote() << QStringLiteral("Projects panel: %1 is not listed: nothing to name")
                               .arg(logname::file(joinPath(m_pending.root, m_pending.parent)));
      scheduleNamingEnd();
    }
  }
}

QString ProjectsPanel::projectKeyOf(const ProjectRow& row) const {
  // The folder's name, which a display name does not change.
  int same = 0;
  for (const ProjectRow& other : m_rows) {
    same += other.folderName == row.folderName ? 1 : 0;
  }
  return same > 1 ? row.root : row.folderName;
}

QTreeWidgetItem* ProjectsPanel::addProjectRow(const ProjectRow& row, const QString& projectKey) {
  // Local and Cloud told apart by the icon and the tooltip (mitcad#173).
  const bool cloud = row.kind == ProjectRow::Kind::Cloud || row.noRemoteChosen;
  auto* top = new QTreeWidgetItem(m_tree);
  top->setText(kName, row.name);
  top->setIcon(kName, themeIcon(cloud ? QStringLiteral("remote-open") : QStringLiteral("home")));
  top->setData(kName, kTypeRole, static_cast<int>(RowType::Project));
  top->setData(kName, kRootRole, row.root);
  top->setData(kName, kPathRole, QString());
  top->setData(kName, kKeyRole, projectKey);
  top->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.") + projectKey);
  top->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
  // Its full name first (elided in the row when it does not fit); its state
  // in full words follows it (applyMarks).
  QStringList tip{row.name};
  // A git remote, never "cloud": the word is MitCad Cloud's (mitcad#2336).
  if (row.kind == ProjectRow::Kind::Cloud) {
    tip << tr("Git: its versions are also in a git repository");
  } else if (row.noRemoteChosen) {
    tip << tr("Git: no remote chosen");
  } else if (row.kind == ProjectRow::Kind::Local) {
    tip << tr("Local project: its versions are on this computer");
  }
  tip << tr("Folder: %1").arg(QDir::toNativeSeparators(row.root));
  if (!row.remoteUrl.isEmpty()) {
    tip << tr("Remote: %1").arg(row.remoteUrl);
  }
  if (row.kind == ProjectRow::Kind::NoHistory) {
    tip << (row.problem.isEmpty() ? tr("The project keeps no versions")
                                  : tr("The project keeps no versions: it is inside the git repository %1")
                                        .arg(QDir::toNativeSeparators(row.problem)));
  } else if (row.kind == ProjectRow::Kind::Missing) {
    tip << tr("The folder is not there any more");
  } else if (!row.problem.isEmpty()) {
    tip << row.problem;
  }
  if (row.truncated) {
    tip << tr("Only the first designs and folders are listed");
  }
  top->setData(kName, kTipRole, tip);
  top->setToolTip(kName, tip.join(QLatin1Char('\n')));
  top->setToolTip(kState, tip.join(QLatin1Char('\n')));
  QHash<QString, QTreeWidgetItem*> folders;
  folders.insert(QString(), top);
  std::function<QTreeWidgetItem*(const QString&)> ensure = [&](const QString& path) -> QTreeWidgetItem* {
    if (QTreeWidgetItem* found = folders.value(path)) {
      return found;
    }
    QTreeWidgetItem* parent = ensure(dirOf(path));
    auto* folder = new QTreeWidgetItem(parent);
    folder->setText(kName, lastPart(path));
    folder->setIcon(kName, themeIcon(QStringLiteral("folder")));
    folder->setData(kName, kTypeRole, static_cast<int>(RowType::Folder));
    folder->setData(kName, kRootRole, row.root);
    folder->setData(kName, kPathRole, path);
    folder->setData(kName, kKeyRole, QStringLiteral("%1/%2/").arg(projectKey, path));
    folder->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.%1/%2/").arg(projectKey, path));
    folder->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
    folder->setToolTip(kName, QStringLiteral("%1\n%2").arg(lastPart(path),
                                                           QDir::toNativeSeparators(QDir(row.root).filePath(path))));
    folders.insert(path, folder);
    return folder;
  };
  for (const QString& folder : row.folders) {
    ensure(folder);
  }
  for (const ProjectDesignRow& design : row.designs) {
    auto* item = new QTreeWidgetItem(ensure(dirOf(design.path)));
    item->setText(kName, designName(design.path));
    // Its preset's icon and name (mitcad#3547), read from its file.
    item->setIcon(kName, themeIcon(designPresetIcon(design.presetRead ? design.preset : QString())));
    item->setData(kName, Qt::AccessibleDescriptionRole, designPresetName(design.preset, design.presetRead));
    item->setData(kName, kTypeRole, static_cast<int>(RowType::Design));
    item->setData(kName, kRootRole, row.root);
    item->setData(kName, kPathRole, design.path);
    item->setData(kName, kKeyRole, QStringLiteral("%1/%2").arg(projectKey, design.path));
    item->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.%1/%2").arg(projectKey, design.path));
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
    item->setToolTip(kName, designTip(row.root, design));
    item->setToolTip(kState, designTip(row.root, design));
    if (m_showPreviews) {
      showPreview(item, design); // as kept from an earlier read, at once
    }
  }
  // Other files (mitcad#2204): after the designs of their folder, with the
  // system's icon for their type, asked once per type (mitcad#5372).
  for (const ProjectFileRow& file : row.files) {
    const QString absolute = QDir(row.root).filePath(file.path);
    auto* item = new QTreeWidgetItem(ensure(dirOf(file.path)));
    item->setText(kName, lastPart(file.path));
    item->setIcon(kName, fileTypeIcon(QFileInfo(absolute)));
    item->setData(kName, kTypeRole, static_cast<int>(RowType::File));
    item->setData(kName, kRootRole, row.root);
    item->setData(kName, kPathRole, file.path);
    item->setData(kName, kKeyRole, QStringLiteral("%1/%2").arg(projectKey, file.path));
    item->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.%1/%2").arg(projectKey, file.path));
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
    item->setToolTip(kName, fileTip(row.root, file));
    item->setToolTip(kState, fileTip(row.root, file));
  }
  // Open unless folded by hand or by Collapse All (mitcad#2619).
  for (auto it = folders.cbegin(); it != folders.cend(); ++it) {
    if (!it.key().isEmpty()) {
      it.value()->setExpanded(!m_folds.isFolded(row.root, it.key()));
    }
  }
  return top;
}

QString ProjectsPanel::designFile(const QTreeWidgetItem* item) const {
  return QDir::cleanPath(QDir(rootOf(item)).filePath(pathOf(item)));
}

void ProjectsPanel::setShowPreviews(bool on) {
  if (on == m_showPreviews) {
    return;
  }
  m_showPreviews = on;
  ProjectsSettings settings = ProjectsSettings::load();
  settings.previews = on;
  settings.save();
  qInfo().noquote() << (on ? QStringLiteral("Projects panel: previews on")
                           : QStringLiteral("Projects panel: previews off"));
  applyPreviews();
}

void ProjectsPanel::applyPreviews() {
  if (rowsHeld()) {
    // Not under the name being typed (a changed row sets its editor's text
    // again) or the row being dragged.
    m_previewsWaiting = true;
    return;
  }
  m_previewsWaiting = false;
  // Without pictures every row has the same height, with them the design
  // rows a height of their own.
  m_tree->setUniformRowHeights(!m_showPreviews);
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (const ProjectDesignRow* design = designOf(*it)) {
      showPreview(*it, *design);
    }
  }
  m_tree->doItemsLayout();
  lookForPreviews();
  emit contentHeightChanged();
  scheduleLayoutLog();
}

void ProjectsPanel::lookForPreviews() {
  QStringList designs;
  if (m_showPreviews) {
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      if (typeOf(*it) == RowType::Design) {
        designs << designFile(*it);
      }
    }
  }
  m_previews->setDesigns(designs, previewPixels());
}

void ProjectsPanel::previewSaved(const QString& path) {
  if (!m_showPreviews) {
    return;
  }
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (typeOf(*it) == RowType::Design && sameRoot(designFile(*it), path)) {
      m_previews->look(designFile(*it));
      return;
    }
  }
}

void ProjectsPanel::previewsFound(const QStringList& designs) {
  if (!m_showPreviews) {
    return;
  }
  if (rowsHeld()) {
    m_previewsWaiting = true;
    return;
  }
  // These rows only, in place: their height is the slot's already.
  const QSet<QString> found(designs.cbegin(), designs.cend());
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (typeOf(*it) != RowType::Design || !found.contains(designFile(*it))) {
      continue;
    }
    if (const ProjectDesignRow* design = designOf(*it)) {
      showPreview(*it, *design);
    }
  }
  scheduleLayoutLog();
}

void ProjectsPanel::showPreview(QTreeWidgetItem* item, const ProjectDesignRow& design) {
  const QIcon preset = themeIcon(designPresetIcon(design.presetRead ? design.preset : QString()));
  if (!m_showPreviews) {
    item->setData(kName, NativePictureSizeRole, QVariant());
    item->setIcon(kName, preset);
    return;
  }
  const QSize slot = previewSlot();
  item->setData(kName, NativePictureSizeRole, slot);
  item->setIcon(kName, designRowIcon(m_previews->picture(designFile(item)), preset, slot, uiIconSize(16)));
}

void ProjectsPanel::updateMarks() {
  if (m_nativeEditing) {
    // Not under the AppKit name editor (mitcad#816): a changed row would
    // replace its native cell, and the editor with it.
    m_marksWaiting = true;
    return;
  }
  if (!m_building) {
    applyMarks();
  }
}

void ProjectsPanel::applyMarks() {
  const QString open = m_host.openDesign ? m_host.openDesign() : QString();
  const QString current = m_host.currentRoot ? m_host.currentRoot() : QString();
  const ProjectIndicator::Remote remote = m_host.currentRemote ? m_host.currentRemote() : ProjectIndicator::Remote();
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    const RowType type = typeOf(item);
    if (type == RowType::Project) {
      if (const ProjectRow* row = project(rootOf(item))) {
        const bool isCurrent = !current.isEmpty() && sameRoot(row->root, current);
        // Compact marks (mitcad#529), the full words in the tooltip after
        // the name.
        const RowMarks marks = projectState(*row, isCurrent ? &remote : nullptr);
        item->setData(kName, kMarksRole, marks.logged());
        item->setText(kState, marks.text);
        item->setIcon(kState, marks.icon.isEmpty() ? QIcon() : themeIcon(marks.icon));
        QStringList tip = item->data(kName, kTipRole).toStringList();
        tip.insert(std::min<qsizetype>(1, tip.size()), marks.full);
        item->setToolTip(kName, tip.join(QLatin1Char('\n')));
        item->setToolTip(kState, tip.join(QLatin1Char('\n')));
        QFont font = item->font(kName);
        font.setBold(isCurrent);
        item->setFont(kName, font);
      }
    } else if (type == RowType::Design) {
      if (const ProjectDesignRow* design = designOf(item)) {
        const RowMarks marks = designState(*design);
        item->setData(kName, kMarksRole, marks.logged());
        item->setText(kState, marks.text);
        item->setIcon(kState, marks.icon.isEmpty() ? QIcon() : themeIcon(marks.icon));
        const bool isOpen = !open.isEmpty() && sameRoot(QDir(rootOf(item)).filePath(design->path), open);
        QFont font = item->font(kName);
        font.setBold(isOpen);
        item->setFont(kName, font);
        item->setFont(kState, font);
      }
    } else if (type == RowType::File) {
      // Other files (mitcad#2204): "new" and "*" as a design's.
      if (const ProjectFileRow* file = fileOf(item)) {
        const RowMarks marks = fileMarks(*file);
        item->setData(kName, kMarksRole, marks.logged());
        item->setText(kState, marks.text);
        item->setIcon(kState, QIcon());
      }
    }
  }
  logTree();
  // The names as shown again (a bold name is wider).
  scheduleLayoutLog();
}

void ProjectsPanel::logTree() {
  const QString open = m_host.openDesign ? m_host.openDesign() : QString();
  const QString current = m_host.currentRoot ? m_host.currentRoot() : QString();
  const ProjectIndicator::Remote remote = m_host.currentRemote ? m_host.currentRemote() : ProjectIndicator::Remote();
  // The lines hold the names marked (mitcad#7044); the lines kept to
  // compare the next ones with hold the same marks, so an unchanged line
  // stays unlogged.
  QStringList projects;
  QStringList names;
  QHash<QString, QString> lines;
  // The design rows' presets (mitcad#3547), for the UI tests: "Projects
  // presets: Shop/Bracket.mitcad part | Shop/Frame.mitcad custom | …"
  // ("unread" for a file that could not be read).
  QStringList presets;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (typeOf(item) != RowType::Project) {
      continue;
    }
    const ProjectRow* row = project(rootOf(item));
    if (row == nullptr) {
      continue;
    }
    const QString key = keyOf(item);
    projects << loggedRowKey(key);
    for (const ProjectDesignRow& design : row->designs) {
      presets << QStringLiteral("%1 %2").arg(logname::file(QStringLiteral("%1/%2").arg(key, design.path)),
                                             !design.presetRead      ? QStringLiteral("unread")
                                             : design.preset.isEmpty() ? QStringLiteral("custom")
                                                                       : design.preset);
    }
    names << QStringLiteral("%1 = %2%3").arg(loggedRowKey(key), logname::project(item->text(kName)),
                                             row->displayName.isEmpty() ? QString() : QStringLiteral(" (set)"));
    const bool isCurrent = !current.isEmpty() && sameRoot(row->root, current);
    QStringList entries;
    for (const QString& folder : row->folders) {
      entries << logname::file(folder) + QLatin1Char('/');
    }
    for (const ProjectDesignRow& design : row->designs) {
      QString entry = QStringLiteral("%1 %2").arg(logname::file(design.path), designState(design).words);
      if (!open.isEmpty() && sameRoot(QDir(row->root).filePath(design.path), open)) {
        entry += QStringLiteral(", open");
      }
      entries << entry;
    }
    // Other files (mitcad#2204): "<path> file, <state>".
    for (const ProjectFileRow& file : row->files) {
      entries << QStringLiteral("%1 file, %2").arg(logname::file(file.path), fileMarks(file).words);
    }
    if (entries.isEmpty()) {
      entries << QStringLiteral("no designs");
    }
    lines.insert(key, QStringLiteral("Projects tree: %1 (%2%3): %4")
                          .arg(loggedRowKey(key), projectState(*row, isCurrent ? &remote : nullptr).words,
                               isCurrent ? QStringLiteral(", current") : QString(),
                               entries.join(QStringLiteral(" | "))));
  }
  QString counted = projects.size() == 1 ? QStringLiteral("Projects panel: 1 project")
                                         : QStringLiteral("Projects panel: %1 projects").arg(projects.size());
  if (!projects.isEmpty()) {
    counted += QStringLiteral(": ") + projects.join(QStringLiteral(" | "));
  }
  if (counted != m_loggedProjects) {
    m_loggedProjects = counted;
    qInfo().noquote() << counted;
  }
  // The rows at the top of the tree (mitcad#173): the projects' keys, in
  // their order; nothing else.
  QStringList topRows;
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    topRows << loggedRowKey(keyOf(m_tree->topLevelItem(i)));
  }
  const QString top = QStringLiteral("Projects top rows: %1").arg(topRows.join(QStringLiteral(" | ")));
  if (!topRows.isEmpty() && top != m_loggedTopRows) {
    m_loggedTopRows = top;
    qInfo().noquote() << top;
  }
  // The names shown (mitcad#152, #173): `Shop = Shop`, a Cloud project's
  // `gripper = github.com/acme/gripper`, `(set)` for a display name.
  const QString named = QStringLiteral("Projects names: %1").arg(names.join(QStringLiteral(" | ")));
  if (!names.isEmpty() && named != m_loggedNames) {
    m_loggedNames = named;
    qInfo().noquote() << named;
  }
  const QString presetLine = QStringLiteral("Projects presets: %1").arg(presets.join(QStringLiteral(" | ")));
  if (!presets.isEmpty() && presetLine != m_loggedPresets) {
    m_loggedPresets = presetLine;
    qInfo().noquote() << presetLine;
  }
  for (auto it = lines.cbegin(); it != lines.cend(); ++it) {
    if (m_loggedTrees.value(it.key()) != it.value()) {
      m_loggedTrees.insert(it.key(), it.value());
      qInfo().noquote() << it.value();
    }
  }
}

void ProjectsPanel::scheduleLayoutLog() {
  if (m_layoutLogPending) {
    return;
  }
  m_layoutLogPending = true;
  // Once the layout has placed the rows (UI tests click there).
  TestSync::singleShot(50, this, [this] {
    m_layoutLogPending = false;
    logLayout();
  });
}

void ProjectsPanel::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  QStringList lines;
  // The indentation per level, the same as the Browser's (mitcad#393).
  lines << QStringLiteral("Projects indentation %1").arg(m_tree->indentation());
  const QRect viewport = m_tree->viewport()->rect();
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const QRect row = m_tree->visualItemRect(*it);
    if (row.isEmpty()) {
      continue; // in a collapsed folder
    }
    if (!viewport.intersects(row)) {
      // Scrolled away (mitcad#3072): logged so, so that a UI test does not
      // click the place an earlier layout logged for it.
      lines << QStringLiteral("Projects row %1 out of sight").arg(loggedRowKey(keyOf(*it)));
      continue;
    }
    const QPoint point = GlassCard::mapToHost(m_tree->viewport(), row.center());
    lines << QStringLiteral("Projects row %1 at %2,%3").arg(loggedRowKey(keyOf(*it))).arg(point.x()).arg(point.y());
  }
  for (QAction* action : m_toolbar->actions()) {
    QWidget* button = m_toolbar->widgetForAction(action);
    if (button == nullptr || !button->isVisible()) {
      continue;
    }
    const QPoint point = GlassCard::mapToHost(button, button->rect().center());
    // By the command's name, without the ellipsis of one that opens a
    // window ("Project Settings…" is logged "Project Settings"): the UI
    // tests click it by that name whichever way the label is written.
    QString name = action->text();
    if (name.endsWith(QChar(0x2026))) {
      name.chop(1);
    } else if (name.endsWith(QStringLiteral("..."))) {
      name.chop(3);
    }
    lines << QStringLiteral("Projects button %1 at %2,%3").arg(name).arg(point.x()).arg(point.y());
  }
  // The width and where its edge is dragged (mitcad#529): the card's grip,
  // or the window's separator right of the dock.
  lines << QStringLiteral("Projects width %1").arg(m_container != nullptr ? m_container->width() : width());
  if (auto* card = qobject_cast<GlassCard*>(m_container.data())) {
    if (card->isWidthAdjustable()) {
      const QPoint point = GlassCard::mapToHost(card, card->widthGripCenter());
      lines << QStringLiteral("Projects edge at %1,%2").arg(point.x()).arg(point.y());
    }
  } else if (auto* dock = qobject_cast<QDockWidget*>(m_container.data())) {
    auto* window = qobject_cast<QMainWindow*>(dock->parentWidget());
    if (window != nullptr && window->centralWidget() != nullptr && !dock->isFloating()) {
      const QRect docked = dock->geometry();
      const QRect central = window->centralWidget()->geometry();
      const int x = central.left() > docked.right() + 1 ? (docked.right() + 1 + central.left()) / 2 : docked.right() + 1;
      const QPoint point = GlassCard::mapToHost(window, QPoint(x, docked.center().y()));
      lines << QStringLiteral("Projects edge at %1,%2").arg(point.x()).arg(point.y());
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedLayout) {
    m_loggedLayout = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
  // Each row's name as shown, its marks and its tooltip (mitcad#529), when
  // they changed: a name elided in the middle keeps its start and end.
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (typeOf(item) == RowType::NewItem || typeOf(item) == RowType::Message) {
      continue;
    }
    const QString shown = m_tree->shownText(item, kName);
    if (shown.isEmpty()) {
      continue; // in a folded folder
    }
    QString marks = item->data(kName, kMarksRole).toString();
    if (marks.isEmpty()) {
      marks = QStringLiteral("none");
    }
    // With Show Previews on, whether a design has one (mitcad#7411), once
    // it was looked for.
    if (m_showPreviews && typeOf(item) == RowType::Design && m_previews->known(designFile(item))) {
      marks += m_previews->picture(designFile(item)).isNull() ? QStringLiteral(", no preview")
                                                              : QStringLiteral(", preview");
    }
    // Marked for a report's log (mitcad#7044). A folder's, design's or
    // file's name as shown is `text`: elided anew at each width, it is no
    // name to remember for the other lines. The tooltip has paths, a
    // remote's address and people.
    const QString line = QStringLiteral("Projects text %1: \"%2\" %3; tooltip: %4")
                             .arg(loggedRowKey(keyOf(item)),
                                  typeOf(item) == RowType::Project ? logname::project(shown) : logname::text(shown),
                                  marks,
                                  logname::text(
                                      item->toolTip(kName).split(QLatin1Char('\n')).join(QStringLiteral(" / "))));
    if (m_loggedTexts.value(keyOf(item)) != line) {
      m_loggedTexts.insert(keyOf(item), line);
      qInfo().noquote() << line;
    }
  }
}

int ProjectsPanel::contentHeight() const {
  int rows = 0;
  int pictures = 0; // the design rows of Show Previews (mitcad#7411)
  const QTreeWidgetItem* picture = nullptr;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    bool shown = true;
    for (QTreeWidgetItem* up = (*it)->parent(); up != nullptr && shown; up = up->parent()) {
      shown = up->isExpanded();
    }
    if (shown && (*it)->data(kName, NativePictureSizeRole).isValid()) {
      ++pictures;
      picture = *it;
    } else {
      rows += shown ? 1 : 0;
    }
  }
  const int rowHeight = std::max(m_tree->sizeHintForRow(0), fontMetrics().height() + 6);
  // No project open (mitcad#2469): the words that say so in sight.
  const int pictureRows = picture != nullptr ? pictures * std::max(m_tree->heightHint(picture), rowHeight) : 0;
  const int body = std::max({rows * rowHeight + pictureRows, 2 * rowHeight, m_tree->emptyTextHeight()});
  return m_toolbar->sizeHint().height() + 2 + body + 2 * m_tree->frameWidth() + 4;
}

void ProjectsPanel::updateActions() {
  QTreeWidgetItem* item = m_tree->currentItem();
  const RowType type = typeOf(item);
  const ProjectRow* row = project(rootOf(item));
  const bool healthy = row != nullptr && (row->kind == ProjectRow::Kind::Local || row->kind == ProjectRow::Kind::Cloud);
  const bool anyProject = healthy || (m_host.currentRoot && !m_host.currentRoot().isEmpty());
  m_newDesign->setEnabled(anyProject && (healthy || row == nullptr));
  m_newFolder->setEnabled(anyProject && (healthy || row == nullptr));
  m_delete->setEnabled(healthy && (type == RowType::Design || type == RowType::Folder || type == RowType::File));
  m_history->setEnabled(healthy && type == RowType::Design);
  m_sync->setEnabled(healthy && row->kind == ProjectRow::Kind::Cloud);
  m_settings->setEnabled(!settingsRoot(item).isEmpty());
}

QString ProjectsPanel::settingsRoot(const QTreeWidgetItem* item) const {
  if (item == nullptr || typeOf(item) == RowType::NewItem || typeOf(item) == RowType::Message) {
    return {};
  }
  const ProjectRow* row = project(rootOf(item));
  const bool healthy = row != nullptr && (row->kind == ProjectRow::Kind::Local || row->kind == ProjectRow::Kind::Cloud);
  return healthy ? row->root : QString();
}

bool ProjectsPanel::settingsOnDoubleClick(QTreeWidgetItem* item) {
  if (typeOf(item) != RowType::Project) {
    return false;
  }
  const QString root = settingsRoot(item);
  const ProjectRow* row = project(root);
  if (row == nullptr || (row->kind != ProjectRow::Kind::Cloud && !row->noRemoteChosen)) {
    return false; // a Local project expands
  }
  m_tree->setCurrentItem(item);
  qInfo().noquote() << QStringLiteral("Projects panel: settings of %1 (double-click on %2)")
                           .arg(logname::file(root), loggedRowKey(keyOf(item)));
  emit projectSettingsRequested(root);
  return true;
}

QString ProjectsPanel::stateText(const QString& root) const {
  const ProjectRow* row = project(root);
  if (row == nullptr) {
    return {};
  }
  const QString current = m_host.currentRoot ? m_host.currentRoot() : QString();
  const bool isCurrent = !current.isEmpty() && sameRoot(row->root, current);
  const ProjectIndicator::Remote remote = m_host.currentRemote ? m_host.currentRemote() : ProjectIndicator::Remote();
  return projectState(*row, isCurrent ? &remote : nullptr).full;
}

// ---------------------------------------------------------------------------
// Rows

ProjectsPanel::RowType ProjectsPanel::typeOf(const QTreeWidgetItem* item) const {
  return item == nullptr ? RowType::NewItem : static_cast<RowType>(item->data(kName, kTypeRole).toInt());
}

QString ProjectsPanel::rootOf(const QTreeWidgetItem* item) const {
  return item == nullptr ? QString() : item->data(kName, kRootRole).toString();
}

QString ProjectsPanel::pathOf(const QTreeWidgetItem* item) const {
  return item == nullptr ? QString() : item->data(kName, kPathRole).toString();
}

QString ProjectsPanel::keyOf(const QTreeWidgetItem* item) const {
  return item == nullptr ? QString() : item->data(kName, kKeyRole).toString();
}

QTreeWidgetItem* ProjectsPanel::projectItem(const QString& root) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (typeOf(*it) == RowType::Project && sameRoot(rootOf(*it), root)) {
      return *it;
    }
  }
  return nullptr;
}

QTreeWidgetItem* ProjectsPanel::folderItem(const QString& root, const QString& folder) const {
  if (folder.isEmpty()) {
    return projectItem(root);
  }
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (typeOf(*it) == RowType::Folder && sameRoot(rootOf(*it), root) && pathOf(*it) == folder) {
      return *it;
    }
  }
  return nullptr;
}

const ProjectRow* ProjectsPanel::project(const QString& root) const {
  if (root.isEmpty()) {
    return nullptr;
  }
  for (const ProjectRow& row : m_rows) {
    if (sameRoot(row.root, root)) {
      return &row;
    }
  }
  return nullptr;
}

const ProjectDesignRow* ProjectsPanel::designOf(const QTreeWidgetItem* item) const {
  const ProjectRow* row = project(rootOf(item));
  if (row == nullptr || typeOf(item) != RowType::Design) {
    return nullptr;
  }
  const QString path = pathOf(item);
  for (const ProjectDesignRow& design : row->designs) {
    if (design.path == path) {
      return &design;
    }
  }
  return nullptr;
}

const ProjectFileRow* ProjectsPanel::fileOf(const QTreeWidgetItem* item) const {
  const ProjectRow* row = project(rootOf(item));
  if (row == nullptr || typeOf(item) != RowType::File) {
    return nullptr;
  }
  const QString path = pathOf(item);
  for (const ProjectFileRow& file : row->files) {
    if (file.path == path) {
      return &file;
    }
  }
  return nullptr;
}

bool ProjectsPanel::hasFileChanges(const QString& root, const QString& path) const {
  const ProjectRow* row = project(root);
  if (row == nullptr) {
    return false;
  }
  for (const ProjectFileRow& file : row->files) {
    const bool within = path.isEmpty() || file.path == path || file.path.startsWith(path + QLatin1Char('/'));
    if (within && (!file.recorded || file.changed)) {
      return true;
    }
  }
  return false;
}

bool ProjectsPanel::fileDropTarget(const QTreeWidgetItem* over, QString* folder) const {
  const RowType type = typeOf(over);
  if (over == nullptr || (type != RowType::Project && type != RowType::Folder) || settingsRoot(over).isEmpty() ||
      m_isEditing) {
    return false;
  }
  if (folder != nullptr) {
    *folder = folderFor(over);
  }
  return true;
}

void ProjectsPanel::filesDropped(QTreeWidgetItem* over, const QStringList& paths) {
  QString folder;
  if (!fileDropTarget(over, &folder) || paths.isEmpty()) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Projects panel: %1 file(s) dropped on %2")
                           .arg(paths.size())
                           .arg(loggedRowKey(keyOf(over)));
  emit addFilesRequested(rootOf(over), folder, paths);
}

QString ProjectsPanel::folderFor(const QTreeWidgetItem* item) const {
  switch (typeOf(item)) {
  case RowType::Folder:
  case RowType::NewItem:
  case RowType::Message: // its path is the folder it is in
    return pathOf(item);
  case RowType::Design:
  case RowType::File:
    return dirOf(pathOf(item));
  case RowType::Project:
    break;
  }
  return {};
}

QString ProjectsPanel::selectedRoot() const { return rootOf(m_tree->currentItem()); }

QString ProjectsPanel::selectedFolder() const { return folderFor(m_tree->currentItem()); }

void ProjectsPanel::reveal(const QString& root) {
  if (root.isEmpty()) {
    return;
  }
  m_revealed.insert(QDir::cleanPath(root));
  if (QTreeWidgetItem* item = projectItem(root)) {
    for (QTreeWidgetItem* up = item; up != nullptr; up = up->parent()) {
      up->setExpanded(true);
    }
    m_tree->setCurrentItem(item);
    m_tree->scrollToItem(item);
  } else {
    m_reveal = QDir::cleanPath(root);
  }
  refresh();
}

// ---------------------------------------------------------------------------
// Names typed in place

void ProjectsPanel::startNewDesign(const QString& root, const QString& folder, const QString& preset) {
  QString chosen = preset;
  if (chosen.isEmpty()) {
    // The preset first (mitcad#3547): remembered, or asked; the folder and
    // the naming that follow are as before.
    const std::optional<QString> answer =
        m_host.chooseDesignPreset ? m_host.chooseDesignPreset(root) : std::optional<QString>(QStringLiteral("hybrid"));
    if (!answer) {
      qInfo().noquote() << QStringLiteral("Projects panel: New Design canceled at the preset");
      return;
    }
    chosen = *answer;
  }
  startNew(false, root, folder, chosen);
}

void ProjectsPanel::startNewFolder(const QString& root, const QString& folder) { startNew(true, root, folder); }

void ProjectsPanel::startNew(bool folder, const QString& root, const QString& parent, const QString& preset) {
  if (m_isEditing) {
    cancelEditing();
  }
  m_hasRequest = false;
  const bool reading = m_task != nullptr;
  // Where the name is typed in sight first (mitcad#1268): a panel that is
  // shown now reads its projects (showEvent), and the name waits for them.
  revealForNaming();
  QTreeWidgetItem* host = folderItem(root, parent);
  if (host == nullptr || m_task != nullptr) {
    // Not read yet (a project just made, the panel just shown) or being
    // read: named once it is, from those rows.
    m_pending = {folder, QDir::cleanPath(root), parent, preset};
    m_hasPending = true;
    m_revealed.insert(QDir::cleanPath(root));
    m_reveal = QDir::cleanPath(root);
    if (reading) {
      m_readAgain = true;
    } else if (m_task == nullptr) {
      refresh();
    }
    qInfo().noquote() << QStringLiteral("Projects panel: a new %1 in %2 is named once the projects are read")
                             .arg(folder ? QStringLiteral("folder") : QStringLiteral("design"),
                                  logname::file(joinPath(QDir::cleanPath(root), parent)));
    return;
  }
  for (QTreeWidgetItem* up = host; up != nullptr; up = up->parent()) {
    up->setExpanded(true);
  }
  const QString name = freeName(folder, rootOf(host), parent, host);
  QTreeWidgetItem* item = addNewRow(host, folder, parent, name);
  m_editing = Editing();
  m_editing.kind = RowType::NewItem;
  m_editing.folder = folder;
  m_editing.root = rootOf(host);
  m_editing.parent = parent;
  m_editing.preset = preset;
  m_editing.item = item;
  m_isEditing = true;
  ++m_editSerial;
  m_tree->setCurrentItem(item);
  m_tree->scrollToItem(item);
  // The name proposed (mitcad#1268), as the editor shows it.
  const QString line = QStringLiteral("Projects panel: naming a new %1 in %2: %3")
                           .arg(folder ? QStringLiteral("folder") : QStringLiteral("design"),
                                loggedRowKey(keyOf(host)), logname::file(name));
  openEditor(item, line);
  emit contentHeightChanged();
  scheduleLayoutLog();
}

QString ProjectsPanel::freeName(bool folder, const QString& root, const QString& parent,
                                const QTreeWidgetItem* host) const {
  // Among the folder's rows, and on disk (mitcad#1268): a design made since
  // the rows were read, one another program wrote or one not listed is
  // there all the same, and the core refuses a name that is (as it does on
  // a system that does not tell the case of letters apart, compared here
  // without it).
  QSet<QString> taken;
  for (int i = 0; host != nullptr && i < host->childCount(); ++i) {
    taken.insert(host->child(i)->text(kName).toLower());
  }
  const QDir dir(parent.isEmpty() ? root : QDir(root).filePath(parent));
  const QStringList entries = dir.entryList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot);
  for (const QString& entry : entries) {
    taken.insert(entry.toLower());
  }
  if (!folder) {
    // Preferences' Name of a new design (mitcad#8218).
    const QString named = newDesignNameFrom(GeneralSettings::load().newDesignName, newDesignTime());
    if (!named.isEmpty()) {
      return freeDesignName(named, taken);
    }
  }
  const QString base = folder ? tr("Folder") : tr("Design");
  for (int n = 1;; ++n) {
    const QString name = QStringLiteral("%1%2").arg(base).arg(n);
    const QString lower = name.toLower();
    if (!taken.contains(lower) && !taken.contains(lower + kSuffix)) {
      return name;
    }
  }
}

QTreeWidgetItem* ProjectsPanel::addNewRow(QTreeWidgetItem* host, bool folder, const QString& parent,
                                          const QString& name) {
  // A folder before the designs, a design after them and before the other
  // files (mitcad#2204).
  int firstDesign = host->childCount();
  int firstFile = host->childCount();
  for (int i = host->childCount() - 1; i >= 0; --i) {
    const RowType type = typeOf(host->child(i));
    if (type == RowType::Design || type == RowType::File) {
      firstDesign = i;
    }
    if (type == RowType::File) {
      firstFile = i;
    }
  }
  auto* item = new QTreeWidgetItem;
  host->insertChild(folder ? firstDesign : firstFile, item);
  item->setText(kName, name);
  item->setIcon(kName, themeIcon(folder ? QStringLiteral("folder") : QStringLiteral("project")));
  item->setData(kName, kTypeRole, static_cast<int>(RowType::NewItem));
  item->setData(kName, kRootRole, rootOf(host));
  item->setData(kName, kPathRole, parent);
  item->setData(kName, kKeyRole, QStringLiteral("%1 (new)").arg(keyOf(host)));
  item->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.%1 (new)").arg(keyOf(host)));
  item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsEditable);
  return item;
}

void ProjectsPanel::revealForNaming() {
  m_namingShown = true;
  if (m_host.showForNaming) {
    m_host.showForNaming(true);
  }
}

void ProjectsPanel::scheduleNamingEnd() {
  if (!m_namingShown) {
    return;
  }
  // Once the event loop is back: the window's answer to the name (queued
  // before this) may open the editor again (nameRefused).
  QMetaObject::invokeMethod(
      this,
      [this] {
        if (!m_namingShown || m_isEditing || m_hasPending) {
          return;
        }
        m_namingShown = false;
        if (m_host.showForNaming) {
          m_host.showForNaming(false);
        }
      },
      Qt::QueuedConnection);
}

void ProjectsPanel::showRefusal(QTreeWidgetItem* item, const QString& message) {
  clearRefusal();
  QTreeWidgetItem* parent = item != nullptr ? item->parent() : nullptr;
  if (parent == nullptr) {
    return;
  }
  // A row of its own below the name (its icon and text not greyed although
  // it takes no clicks: a click there would end the editor).
  auto* row = new QTreeWidgetItem;
  parent->insertChild(parent->indexOfChild(item) + 1, row);
  const QIcon warning = themeIcon(QStringLiteral("warning"));
  QIcon icon;
  const QPixmap mark = warning.pixmap(m_tree->iconSize(), devicePixelRatioF());
  icon.addPixmap(mark, QIcon::Normal);
  icon.addPixmap(mark, QIcon::Disabled);
  row->setText(kName, message);
  row->setIcon(kName, icon);
  row->setToolTip(kName, message);
  row->setForeground(kName, m_tree->palette().brush(QPalette::Active, QPalette::Text));
  row->setData(kName, kTypeRole, static_cast<int>(RowType::Message));
  row->setData(kName, kRootRole, rootOf(item));
  row->setData(kName, kPathRole, folderFor(item));
  row->setData(kName, kKeyRole, QStringLiteral("%1 (message)").arg(keyOf(item)));
  row->setData(kName, NativeControlIdentifierRole, QStringLiteral("projects.row.%1 (message)").arg(keyOf(item)));
  row->setFlags(Qt::NoItemFlags);
  row->setFirstColumnSpanned(true);
  m_messageItem = row;
  emit contentHeightChanged();
  scheduleLayoutLog();
}

void ProjectsPanel::clearRefusal() {
  if (m_messageItem != nullptr) {
    delete m_messageItem;
    m_messageItem = nullptr;
    emit contentHeightChanged();
  }
}

void ProjectsPanel::openEditor(QTreeWidgetItem* item, const QString& line) {
  // After the menu or the dialog that asked for it has closed and given the
  // focus back, so that the editor keeps it.
  const int serial = m_editSerial;
  TestSync::singleShot(0, this, [this, item, line, serial] {
    if (!m_isEditing || m_editing.item != item || serial != m_editSerial) {
      return;
    }
    m_tree->setCurrentItem(item);
    m_tree->scrollToItem(item);
    if (m_openNativeEditor) {
      // The AppKit presentation's own editor in its row, not the hidden
      // tree's (mitcad#816); its end comes back to finishNativeEditing.
      m_nativeEditing = true;
      qInfo().noquote() << line;
      if (!m_openNativeEditor(m_tree->indexOf(item), item->text(kName)) && m_nativeEditing) {
        m_nativeEditing = false;
        editingClosed(false);
      }
      return;
    }
    m_tree->setFocus(Qt::OtherFocusReason);
    m_tree->editItem(item, kName);
    // The editor has the focus and the name selected, so that typing
    // replaces it (mitcad#1268).
    if (auto* editor = qobject_cast<QLineEdit*>(m_tree->indexWidget(m_tree->indexOf(item)))) {
      editor->setFocus(Qt::OtherFocusReason);
      editor->selectAll();
    }
    qInfo().noquote() << line;
    logEditor(item);
    scheduleLayoutLog();
  });
}

void ProjectsPanel::logEditor(QTreeWidgetItem* item) {
  QWidget* editor = m_tree->indexWidget(m_tree->indexOf(item));
  const auto* field = qobject_cast<QLineEdit*>(editor);
  const bool focused = editor != nullptr && editor->window()->focusWidget() == editor;
  const bool selected = field != nullptr && (field->text().isEmpty() || field->selectedText() == field->text());
  const bool inSight = editor != nullptr && editor->isVisible() && isVisible() &&
                       m_tree->viewport()->rect().intersects(m_tree->visualItemRect(item));
  qInfo().noquote() << QStringLiteral("Projects panel: name editor on %1: \"%2\", %3, %4, %5")
                           .arg(loggedRowKey(keyOf(item)),
                                logname::file(field != nullptr ? field->text() : item->text(kName)),
                                focused ? QStringLiteral("focused") : QStringLiteral("not focused"),
                                selected ? QStringLiteral("all selected") : QStringLiteral("not all selected"),
                                inSight ? QStringLiteral("in sight") : QStringLiteral("not in sight"));
}

void ProjectsPanel::startRename(QTreeWidgetItem* item) {
  const RowType type = typeOf(item);
  if (type != RowType::Design && type != RowType::Folder && type != RowType::File) {
    return;
  }
  if (m_isEditing) {
    cancelEditing();
  }
  m_hasRequest = false;
  revealForNaming();
  m_editing = Editing();
  m_editing.kind = type;
  m_editing.folder = type == RowType::Folder;
  m_editing.file = type == RowType::File;
  m_editing.root = rootOf(item);
  m_editing.parent = dirOf(pathOf(item));
  m_editing.from = pathOf(item);
  m_editing.item = item;
  m_isEditing = true;
  ++m_editSerial;
  m_tree->setCurrentItem(item);
  openEditor(item, QStringLiteral("Projects panel: renaming %1").arg(loggedRowKey(keyOf(item))));
}

bool ProjectsPanel::cancelEditing() {
  if (!m_isEditing) {
    return false;
  }
  // The editor, if it is open already.
  m_tree->cancelEdit();
  editingClosed(false);
  return true;
}

void ProjectsPanel::treeEditorClosed(bool accepted, bool hidden) {
  const int serial = m_editSerial;
  // Once the view is done with the editor (the row of a new name goes).
  QMetaObject::invokeMethod(
      this,
      [this, serial, accepted, hidden] {
        if (serial != m_editSerial || !m_isEditing || m_nativeEditing) {
          return; // ended already, or another editor's
        }
        if (accepted && hidden) {
          // A click elsewhere ended an editor nobody saw: not taken.
          qInfo().noquote()
              << QStringLiteral("Projects panel: the name editor was not in sight: the name is not taken");
          editingClosed(false);
          return;
        }
        editingClosed(accepted);
      },
      Qt::QueuedConnection);
}

void ProjectsPanel::editingClosed(bool accepted) {
  if (!m_isEditing) {
    return;
  }
  if (m_nativeEditing) {
    // Closed from here (Esc in the window, another name started): the
    // AppKit editor goes without a result of its own (mitcad#816).
    m_nativeEditing = false;
    if (m_closeNativeEditor) {
      m_closeNativeEditor();
    }
  }
  clearRefusal();
  const Editing editing = m_editing;
  const QString typed = editing.item != nullptr ? editing.item->text(kName).trimmed() : QString();
  const QString what = namingWhat(editing.kind == RowType::NewItem, editing.folder, editing.from);
  // The naming ends: a new name's row goes (the project's tree read again
  // shows what was made).
  const auto end = [this, &editing] {
    m_isEditing = false;
    m_editing = Editing();
    if (editing.kind == RowType::NewItem && editing.item != nullptr) {
      delete editing.item;
    }
  };
  if (!accepted || editing.item == nullptr) {
    end();
    qInfo().noquote() << QStringLiteral("Projects panel: %1 cancelled").arg(what);
    if (editing.kind != RowType::NewItem && editing.item != nullptr) {
      editing.item->setText(kName, editing.folder || editing.file ? lastPart(editing.from) : designName(editing.from));
    }
    applyWaitingRows();
    scheduleNamingEnd();
    return;
  }
  QString name = typed;
  // A design's name without .mitcad; another file's whole name, its type
  // too (mitcad#2204).
  if (!editing.folder && !editing.file && name.endsWith(kSuffix, Qt::CaseInsensitive)) {
    name.chop(kSuffix.size());
    name = name.trimmed();
  }
  static const QString forbidden = QStringLiteral("/\\<>:\"|?*");
  bool bad = name.isEmpty() || name.startsWith(QLatin1Char('.')) || name.endsWith(QLatin1Char('.'));
  for (const QChar c : name) {
    bad = bad || forbidden.contains(c) || c.category() == QChar::Other_Control;
  }
  if (bad) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 refused: the name \"%2\"").arg(what, logname::file(name));
    const QString message = tr("“%1” cannot be a name: it may not be empty, start or end with a dot, or hold "
                               "/ \\ < > : \" | ? *.")
                                .arg(name);
    emit statusMessage(message, true);
    // The editor stays on the row with what was typed, the refusal below it
    // (mitcad#1268), so that another name can be typed.
    showRefusal(editing.item, message);
    ++m_editSerial;
    openEditor(editing.item,
               QStringLiteral("Projects panel: %1 refused at %2: %3")
                   .arg(what, loggedRowKey(keyOf(editing.item)), logname::text(message)));
    return;
  }
  const QString file = editing.folder || editing.file ? name : name + kSuffix;
  const QString path = joinPath(editing.parent, file);
  end();
  if (editing.kind != RowType::NewItem && path == editing.from) {
    applyWaitingRows();
    qInfo().noquote() << QStringLiteral("Projects panel: %1: the same name").arg(what);
    scheduleNamingEnd();
    return;
  }
  if (editing.kind == RowType::NewItem) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 %2 in %3")
                             .arg(what, logname::file(path), logname::file(editing.root));
  } else {
    qInfo().noquote() << QStringLiteral("Projects panel: rename %1 to %2")
                             .arg(logname::file(editing.from), logname::file(path));
  }
  applyWaitingRows();
  // Answered by the window: a refusal opens the editor again (nameRefused).
  m_request = Request();
  m_request.root = editing.root;
  m_request.path = path;
  m_request.from = editing.kind == RowType::NewItem ? QString() : editing.from;
  m_request.folder = editing.folder;
  m_request.file = editing.file;
  m_request.preset = editing.preset;
  m_hasRequest = true;
  if (editing.kind != RowType::NewItem) {
    emit moveRequested(editing.root, editing.from, path, editing.folder);
  } else if (editing.folder) {
    emit newFolderRequested(editing.root, path);
  } else {
    emit newDesignRequested(editing.root, path, editing.preset);
  }
  scheduleNamingEnd();
}

bool ProjectsPanel::nameRefused(const QString& root, const QString& path, const QString& from,
                                const QString& message) {
  if (!m_hasRequest || !sameRoot(m_request.root, root) || m_request.path != path || m_request.from != from) {
    return false;
  }
  const Request request = m_request;
  m_hasRequest = false;
  if (m_isEditing) {
    cancelEditing();
  }
  const QString parent = dirOf(path);
  const QString name = request.folder || request.file ? lastPart(path) : designName(path);
  Editing editing;
  editing.folder = request.folder;
  editing.file = request.file;
  editing.preset = request.preset;
  QTreeWidgetItem* item = nullptr;
  if (from.isEmpty()) {
    QTreeWidgetItem* host = folderItem(root, parent);
    if (host == nullptr) {
      return false;
    }
    for (QTreeWidgetItem* up = host; up != nullptr; up = up->parent()) {
      up->setExpanded(true);
    }
    item = addNewRow(host, request.folder, parent, name);
    editing.kind = RowType::NewItem;
    editing.root = rootOf(host);
    editing.parent = parent;
  } else {
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr && item == nullptr; ++it) {
      const RowType type = typeOf(*it);
      if ((type == RowType::Design || type == RowType::Folder || type == RowType::File) &&
          sameRoot(rootOf(*it), root) && pathOf(*it) == from) {
        item = *it;
      }
    }
    if (item == nullptr) {
      return false;
    }
    item->setText(kName, name);
    editing.kind = typeOf(item);
    editing.root = rootOf(item);
    editing.parent = dirOf(from);
    editing.from = from;
  }
  editing.item = item;
  m_editing = editing;
  m_isEditing = true;
  ++m_editSerial;
  revealForNaming();
  showRefusal(item, message);
  m_tree->setCurrentItem(item);
  m_tree->scrollToItem(item);
  const QString what = namingWhat(editing.kind == RowType::NewItem, editing.folder, editing.from);
  openEditor(item, QStringLiteral("Projects panel: %1 refused at %2: %3")
                       .arg(what, loggedRowKey(keyOf(item)), logname::text(message)));
  emit contentHeightChanged();
  scheduleLayoutLog();
  return true;
}

// ---------------------------------------------------------------------------
// Actions

void ProjectsPanel::openCurrent() {
  QTreeWidgetItem* item = m_tree->currentItem();
  switch (typeOf(item)) {
  case RowType::Design:
    qInfo().noquote() << QStringLiteral("Projects panel: open %1").arg(loggedRowKey(keyOf(item)));
    emit openRequested({QDir::cleanPath(QDir(rootOf(item)).filePath(pathOf(item)))});
    break;
  case RowType::Project:
    if (const ProjectRow* row = project(rootOf(item)); row != nullptr && row->kind == ProjectRow::Kind::NoHistory) {
      emit openProjectRequested(row->root);
      break;
    }
    item->setExpanded(!item->isExpanded());
    break;
  case RowType::Folder:
    item->setExpanded(!item->isExpanded());
    break;
  case RowType::File:
    // With the system's app (mitcad#2204).
    qInfo().noquote() << QStringLiteral("Projects panel: open %1").arg(loggedRowKey(keyOf(item)));
    emit openFileRequested(QDir::cleanPath(QDir(rootOf(item)).filePath(pathOf(item))));
    break;
  case RowType::NewItem:
  case RowType::Message:
    break;
  }
}

void ProjectsPanel::openSelected() {
  QList<QTreeWidgetItem*> designs = selectedDesigns();
  if (designs.size() < 2) {
    openCurrent();
    return;
  }
  // The current row's design last: it ends up in front.
  if (const qsizetype at = designs.indexOf(m_tree->currentItem()); at >= 0) {
    designs.move(at, designs.size() - 1);
  }
  QStringList paths;
  for (const QTreeWidgetItem* design : std::as_const(designs)) {
    qInfo().noquote() << QStringLiteral("Projects panel: open %1").arg(loggedRowKey(keyOf(design)));
    paths << QDir::cleanPath(QDir(rootOf(design)).filePath(pathOf(design)));
  }
  emit openRequested(paths);
}

void ProjectsPanel::renameCurrent() {
  QTreeWidgetItem* item = m_tree->currentItem();
  const ProjectRow* row = project(rootOf(item));
  if (row != nullptr && (row->kind == ProjectRow::Kind::Local || row->kind == ProjectRow::Kind::Cloud)) {
    startRename(item);
  }
}

void ProjectsPanel::deleteCurrent() {
  QTreeWidgetItem* item = m_tree->currentItem();
  const RowType type = typeOf(item);
  const ProjectRow* row = project(rootOf(item));
  if (row == nullptr || (row->kind != ProjectRow::Kind::Local && row->kind != ProjectRow::Kind::Cloud) ||
      (type != RowType::Design && type != RowType::Folder && type != RowType::File)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Projects panel: delete %1").arg(loggedRowKey(keyOf(item)));
  emit deleteRequested(rootOf(item), pathOf(item), type == RowType::Folder);
}

void ProjectsPanel::contextMenu(const QPoint& at) {
  QTreeWidgetItem* item = m_tree->itemAt(at);
  if (item != nullptr && typeOf(item) == RowType::Message) {
    return; // a refusal's row: nothing to do there, and the editor above it stays
  }
  if (item != nullptr) {
    // A right click selects the row; one of several selected designs keeps
    // them selected (mitcad#8212), as a left press does.
    const QModelIndex index = m_tree->indexOf(item);
    if (typeOf(item) == RowType::Design && item->isSelected() && selectedDesigns().size() > 1) {
      m_tree->selectionModel()->setCurrentIndex(index, QItemSelectionModel::NoUpdate);
    } else if (item != m_tree->currentItem() || !item->isSelected()) {
      m_tree->setCurrentItem(item);
      // That row alone, whatever keys are down now.
      m_tree->selectionModel()->select(index, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
    }
  }
  LoggedMenu menu(this);
  const RowType type = typeOf(item);
  const QString root = rootOf(item);
  const ProjectRow* row = project(root);
  const bool healthy = row != nullptr && (row->kind == ProjectRow::Kind::Local || row->kind == ProjectRow::Kind::Cloud);
  const QString folder = folderFor(item);
  // Other files (mitcad#2204): Add Files… into a project or folder, Record
  // Changes of a file, a folder or a project (enabled when there are some).
  const auto addFiles = [&](const QString& into) {
    menu.add(QStringLiteral("add"), tr("Add Files…"), [this, root, into] {
      qInfo().noquote() << QStringLiteral("Projects panel: add files to %1").arg(logname::file(joinPath(root, into)));
      emit addFilesRequested(root, into, {});
    });
  };
  const auto recordChanges = [&](const QString& changed) {
    if (hasFileChanges(root, changed)) {
      menu.add(QString(), tr("Record Changes"), [this, root, changed] {
        qInfo().noquote() << QStringLiteral("Projects panel: record the changes of %1")
                                 .arg(logname::file(joinPath(root, changed)));
        emit recordRequested(root, changed);
      });
    }
  };
  if (item != nullptr && type == RowType::File && healthy) {
    menu.add(QString(), tr("Open"), [this] { openCurrent(); });
    menu.add(QStringLiteral("edit"), tr("Rename"), [this] { renameCurrent(); });
    menu.add(QStringLiteral("delete"), tr("Delete"), [this] { deleteCurrent(); });
    recordChanges(pathOf(item));
    menu.add(QString(), tr("Show in Folder"),
             [this, root, folder] { emit showInFolderRequested(QDir(root).filePath(folder)); });
    menu.separator();
    addFiles(folder);
    menu.exec(m_tree->viewport()->mapToGlobal(at));
    return;
  }
  if (item != nullptr && type == RowType::Design && healthy) {
    menu.add(QString(), tr("Open"), [this] { openSelected(); });
    menu.add(QStringLiteral("edit"), tr("Rename"), [this] { renameCurrent(); });
    // A copy of its own (mitcad#6254).
    menu.add(QStringLiteral("copy"), tr("Duplicate Design…"),
             [this, root, path = pathOf(item)] { emit duplicateRequested(root, path); },
             tr("Makes a separate copy of the saved design; unsaved changes are not included"));
    // Into another project (mitcad#6695).
    menu.add(QString(), tr("Move to Project…"),
             [this, root, path = pathOf(item)] { emit moveToProjectRequested(root, path, QString(), QString()); },
             tr("Moves the design into another project; this project's history keeps it"));
    menu.add(QStringLiteral("delete"), tr("Delete"), [this] { deleteCurrent(); });
    menu.add(QStringLiteral("version-history"), tr("Version History…"),
             [this, root, path = pathOf(item)] { emit versionHistoryRequested(root, path); });
    menu.add(QString(), tr("Show in Folder"),
             [this, root, folder] { emit showInFolderRequested(QDir(root).filePath(folder)); });
    menu.separator();
  }
  // Publish Design to MitCad Cloud… (mitcad#2470): a copy of the design as
  // a project of its own, from a project of any kind.
  if (item != nullptr && type == RowType::Design && row != nullptr) {
    const QString design = QDir::cleanPath(QDir(root).filePath(pathOf(item)));
    menu.add(QStringLiteral("cloud"), tr("Publish Design to MitCad Cloud…"),
             [this, design] { emit publishDesignRequested(design); });
    menu.separator();
  }
  if (item != nullptr && type == RowType::Folder && healthy) {
    menu.add(QStringLiteral("new-design"), tr("New Design"), [this, root, folder] { startNewDesign(root, folder); });
    menu.add(QStringLiteral("folder"), tr("New Folder"), [this, root, folder] { startNewFolder(root, folder); });
    menu.add(QStringLiteral("edit"), tr("Rename"), [this] { renameCurrent(); });
    menu.add(QStringLiteral("delete"), tr("Delete"), [this] { deleteCurrent(); });
    menu.add(QString(), tr("Show in Folder"),
             [this, root, folder] { emit showInFolderRequested(QDir(root).filePath(folder)); });
    menu.separator();
    addFiles(folder);
    recordChanges(folder);
    // Collapse All ends a row's menu, as in the Browser (mitcad#2619). The
    // row is found again: a read while the menu is open rebuilds the rows.
    menu.separator();
    menu.add(QString(), tr("Collapse All"), [this, root, folder] { collapseAll(folderItem(root, folder)); });
    menu.exec(m_tree->viewport()->mapToGlobal(at));
    return;
  }
  if (item != nullptr && type == RowType::Design && healthy) {
    menu.add(QStringLiteral("new-design"), tr("New Design"), [this, root, folder] { startNewDesign(root, folder); });
    menu.add(QStringLiteral("folder"), tr("New Folder"), [this, root, folder] { startNewFolder(root, folder); });
    menu.exec(m_tree->viewport()->mapToGlobal(at));
    return;
  }
  if (item != nullptr && type == RowType::Project && row != nullptr) {
    if (healthy) {
      menu.add(QStringLiteral("new-design"), tr("New Design"), [this, root] { startNewDesign(root, QString()); });
      menu.add(QStringLiteral("folder"), tr("New Folder"), [this, root] { startNewFolder(root, QString()); });
      addFiles(QString());
      recordChanges(QString());
      menu.add(QString(), tr("Show in Folder"), [this, root] { emit showInFolderRequested(root); });
      menu.add(QStringLiteral("settings"), tr("Project Settings…"), [this, root] { emit projectSettingsRequested(root); });
      if (row->kind == ProjectRow::Kind::Cloud) {
        menu.add(QStringLiteral("sync"), tr("Sync Now"), [this, root] { emit syncRequested(root); });
      }
    } else if (row->kind == ProjectRow::Kind::NoHistory) {
      menu.add(QString(), tr("Open Project"), [this, root] { emit openProjectRequested(root); });
      menu.add(QString(), tr("Show in Folder"), [this, root] { emit showInFolderRequested(root); });
    }
    menu.separator();
    if (row->kind == ProjectRow::Kind::MitCadCloud && !row->cloudProjectId.isEmpty()) {
      const QString id = row->cloudProjectId;
      const QString name = row->name;
      menu.add(QString(), tr("Delete from MitCad Cloud…"),
               [this, root, id, name] { emit deleteFromCloudRequested(root, id, name); });
    }
    // The folder stops being a project (mitcad#1562); not for a folder
    // that is gone or cannot be read.
    if (healthy || row->kind == ProjectRow::Kind::NoHistory) {
      menu.add(QString(), tr("Remove Project…"), [this, root] { emit removeProjectRequested(root); });
    }
    // The project's folders folded, the project's row open (mitcad#2619).
    if (healthy) {
      menu.separator();
      menu.add(QString(), tr("Collapse All"), [this, root] { collapseAll(projectItem(root)); });
    }
  }
  menu.separator();
  menu.add(QStringLiteral("new-project"), tr("New Project…"),
           [this] { emit commandRequested(QStringLiteral("file.new_project")); });
  menu.add(QStringLiteral("remote-open"), tr("Open from Git…"),
           [this] { emit commandRequested(QStringLiteral("file.open_remote")); });
  menu.add(QStringLiteral("folder"), tr("Add Existing Project Folder…"), [this] { emit addFolderRequested(); });
  menu.exec(m_tree->viewport()->mapToGlobal(at));
}

// ---------------------------------------------------------------------------
// Folded folders (mitcad#2619)

void ProjectsPanel::collapseAll(QTreeWidgetItem* item) {
  const RowType type = typeOf(item);
  if (item == nullptr || (type != RowType::Project && type != RowType::Folder)) {
    return;
  }
  const QString root = rootOf(item);
  const QString folder = type == RowType::Folder ? pathOf(item) : QString();
  QVector<QTreeWidgetItem*> below;
  collectFolders(item, static_cast<int>(RowType::Folder), below);
  QStringList paths;
  for (const QTreeWidgetItem* each : std::as_const(below)) {
    paths << pathOf(each);
  }
  // Kept first, all at once (the rows' signals below keep nothing).
  ProjectFolds kept = ProjectFolds::load();
  if (kept.foldBranch(root, folder, paths)) {
    kept.save();
  }
  m_folds = kept;
  // The deepest first, so that the rows in sight are laid out once. A
  // folder under a closed one is folded too (QTreeView keeps the state of
  // hidden rows).
  m_folding = true;
  for (auto it = below.crbegin(); it != below.crend(); ++it) {
    (*it)->setExpanded(false);
  }
  // A folder's own row folds; a project's opens, its top-level folders and
  // designs in sight.
  item->setExpanded(type == RowType::Project);
  m_folding = false;
  qInfo().noquote() << QStringLiteral("Projects panel: collapse all in %1 (%2 folder(s) folded)")
                           .arg(loggedRowKey(keyOf(item)))
                           .arg(below.size() + (type == RowType::Folder ? 1 : 0));
  logFolders();
  emit contentHeightChanged();
  scheduleLayoutLog();
}

void ProjectsPanel::keepFold(const QTreeWidgetItem* folder, bool folded) {
  if (typeOf(folder) != RowType::Folder) {
    return;
  }
  // Read again first: another window's panel may have kept folds since.
  ProjectFolds kept = ProjectFolds::load();
  if (kept.setFolded(rootOf(folder), pathOf(folder), folded)) {
    kept.save();
  }
  m_folds = kept;
}

void ProjectsPanel::logFolders() {
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* project = m_tree->topLevelItem(i);
    if (typeOf(project) != RowType::Project) {
      continue;
    }
    QVector<QTreeWidgetItem*> folders;
    collectFolders(project, static_cast<int>(RowType::Folder), folders);
    if (folders.isEmpty()) {
      continue;
    }
    std::sort(folders.begin(), folders.end(),
              [this](const QTreeWidgetItem* a, const QTreeWidgetItem* b) { return pathOf(a) < pathOf(b); });
    QStringList states;
    for (const QTreeWidgetItem* folder : std::as_const(folders)) {
      states << QStringLiteral("%1/ %2").arg(logname::file(pathOf(folder)), folder->isExpanded()
                                                                                ? QStringLiteral("open")
                                                                                : QStringLiteral("folded"));
    }
    const QString key = keyOf(project);
    const QString line =
        QStringLiteral("Projects folders %1: %2").arg(loggedRowKey(key), states.join(QStringLiteral(", ")));
    if (m_loggedFolders.value(key) != line) {
      m_loggedFolders.insert(key, line);
      qInfo().noquote() << line;
    }
  }
}

bool ProjectsPanel::dropTarget(const QTreeWidgetItem* dragged, const QTreeWidgetItem* over, QString* folder) const {
  if (dragged == nullptr || over == nullptr || dragged == over) {
    return false;
  }
  const RowType type = typeOf(dragged);
  if (type != RowType::Design && type != RowType::Folder && type != RowType::File) {
    return false;
  }
  const QString root = rootOf(dragged);
  if (root.isEmpty() || rootOf(over).isEmpty()) {
    return false;
  }
  const bool between = !sameRoot(rootOf(over), root);
  if (between) {
    // Designs only, as Move to Project… offers it (mitcad#6695).
    const ProjectRow* here = project(root);
    const ProjectRow* there = project(rootOf(over));
    if (type != RowType::Design || here == nullptr || there == nullptr ||
        (here->kind != ProjectRow::Kind::Local && here->kind != ProjectRow::Kind::Cloud) ||
        (there->kind != ProjectRow::Kind::Local && there->kind != ProjectRow::Kind::Cloud &&
         there->kind != ProjectRow::Kind::MitCadCloud)) {
      return false;
    }
  }
  QString target;
  switch (typeOf(over)) {
  case RowType::Project:
    break;
  case RowType::Folder:
    target = pathOf(over);
    break;
  case RowType::Design:
  case RowType::File:
    target = dirOf(pathOf(over));
    break;
  case RowType::NewItem:
  case RowType::Message:
    return false;
  }
  // Only designs go between projects (above).
  if (!between && !movesInto(pathOf(dragged), type == RowType::Folder, target)) {
    return false; // where it is, or a folder into itself
  }
  if (folder != nullptr) {
    *folder = target;
  }
  return true;
}

void ProjectsPanel::dropped(QTreeWidgetItem* dragged, QTreeWidgetItem* over) {
  QString folder;
  if (!dropTarget(dragged, over, &folder)) {
    qInfo().noquote() << QStringLiteral("Projects panel: drop of %1 refused%2")
                             .arg(loggedRowKey(keyOf(dragged)),
                                  over != nullptr ? QStringLiteral(" on %1").arg(loggedRowKey(keyOf(over)))
                                                  : QString());
    if (over != nullptr && dragged != nullptr && !rootOf(over).isEmpty() && !sameRoot(rootOf(over), rootOf(dragged))) {
      const ProjectRow* here = project(rootOf(dragged));
      emit statusMessage(typeOf(dragged) != RowType::Design
                             ? tr("Files and folders move only within their project.")
                         : here != nullptr && here->kind == ProjectRow::Kind::MitCadCloud
                             ? tr("A design of a MitCad Cloud project moves only within its project.")
                             : tr("A design moves only to a project that keeps versions."),
                         false);
    }
    return;
  }
  const QString from = pathOf(dragged);
  if (!sameRoot(rootOf(over), rootOf(dragged))) {
    qInfo().noquote() << QStringLiteral("Projects panel: drag %1 to %2 of another project")
                             .arg(loggedRowKey(keyOf(dragged)), loggedRowKey(keyOf(over)));
    emit moveToProjectRequested(rootOf(dragged), from, rootOf(over), folder);
    return;
  }
  const QString to = joinPath(folder, lastPart(from));
  qInfo().noquote() << QStringLiteral("Projects panel: drag %1 to %2").arg(logname::file(from), logname::file(to));
  emit moveRequested(rootOf(dragged), from, to, typeOf(dragged) == RowType::Folder);
}

bool ProjectsPanel::viewTakes(const QTreeWidgetItem* dragged, const QPoint& global) const {
  // Designs only: a folder or another file has nothing to insert.
  return typeOf(dragged) == RowType::Design && m_host.viewTakesDesign && m_host.viewTakesDesign(global);
}

QList<QTreeWidgetItem*> ProjectsPanel::designsOfDrag(QTreeWidgetItem* dragged) const {
  if (typeOf(dragged) != RowType::Design) {
    return {};
  }
  QList<QTreeWidgetItem*> designs{dragged};
  if (dragged->isSelected()) {
    for (QTreeWidgetItem* design : selectedDesigns()) {
      if (design != dragged) {
        designs << design;
      }
    }
  }
  return designs;
}

void ProjectsPanel::showDropHint(QTreeWidgetItem* dragged) {
  const auto count = static_cast<int>(designsOfDrag(dragged).size());
  if (count == 0) {
    emit dropHintChanged(QString());
    return;
  }
  qInfo().noquote() << QStringLiteral("Projects panel: a drop inserts %1 designs").arg(count);
  emit dropHintChanged(tr("Drop to insert %n design(s)", nullptr, count));
}

void ProjectsPanel::droppedOnView(QTreeWidgetItem* dragged, const QPoint& global) {
  if (typeOf(dragged) != RowType::Design || !m_host.designDroppedOnView) {
    return;
  }
  // The dragged design first (it goes in at the drop), then the others
  // selected with it in the rows' order (mitcad#5418).
  const auto fileOf = [this](const QTreeWidgetItem* design) {
    return QDir::cleanPath(QDir(rootOf(design)).filePath(pathOf(design)));
  };
  QStringList paths;
  QStringList keys;
  for (const QTreeWidgetItem* design : designsOfDrag(dragged)) {
    paths << fileOf(design);
    keys << loggedRowKey(keyOf(design));
  }
  qInfo().noquote() << QStringLiteral("Projects panel: drop of %1 on the 3D view").arg(keys.join(QStringLiteral(" | ")));
  // The dragged row alone stays selected (mitcad#6692): the next drag of a
  // design takes that one, not the others of this drop again. The tree's
  // own setCurrentIndex makes it the row a later Shift+click selects from;
  // the selection is set after it, whatever keys are down now. Before the
  // window hears of the drop, as the rows may be read again then.
  const QModelIndex row = m_tree->indexOf(dragged);
  m_tree->setCurrentIndex(row);
  m_tree->selectionModel()->select(row, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
  QStringList left;
  for (const QTreeWidgetItem* design : selectedDesigns()) {
    left << loggedRowKey(keyOf(design));
  }
  qInfo().noquote() << QStringLiteral("Projects panel: selected after the drop: %1").arg(left.join(QStringLiteral(" | ")));
  m_host.designDroppedOnView(paths, global);
}

QList<QTreeWidgetItem*> ProjectsPanel::selectedDesigns() const {
  QList<QTreeWidgetItem*> designs;
  for (QTreeWidgetItemIterator it(m_tree, QTreeWidgetItemIterator::Selected); *it != nullptr; ++it) {
    if (typeOf(*it) == RowType::Design) {
      designs << *it;
    }
  }
  return designs;
}

void ProjectsPanel::limitSelection() {
  if (m_building || m_limitingSelection) {
    return;
  }
  const QList<QTreeWidgetItem*> selected = m_tree->selectedItems();
  if (selected.size() < 2) {
    return;
  }
  // Several designs stay; with any other row, that row alone (the current
  // one, or the first selected when the current one was just deselected).
  QTreeWidgetItem* current = m_tree->currentItem();
  QTreeWidgetItem* anchor = current != nullptr && current->isSelected() ? current : selected.first();
  const bool designs = typeOf(anchor) == RowType::Design;
  {
    const QScopedValueRollback<bool> limiting(m_limitingSelection, true);
    for (QTreeWidgetItem* item : selected) {
      if (designs ? typeOf(item) != RowType::Design : item != anchor) {
        item->setSelected(false);
      }
    }
  }
  const QList<QTreeWidgetItem*> kept = selectedDesigns();
  if (kept.size() > 1) {
    QStringList keys;
    for (const QTreeWidgetItem* design : kept) {
      keys << loggedRowKey(keyOf(design));
    }
    qInfo().noquote() << QStringLiteral("Projects panel selected %1 designs: %2")
                             .arg(kept.size())
                             .arg(keys.join(QStringLiteral(" | ")));
  }
}

// ---------------------------------------------------------------------------
// The AppKit presentation's keys, name editor and drags (mitcad#816)

bool ProjectsPanel::treeKey(int key) {
  if (m_tree->editing() || m_tree->currentItem() == nullptr) {
    return false;
  }
  if (key == Qt::Key_F2) {
    renameCurrent();
    return true;
  }
  if (isDeleteKey(key)) {
    deleteCurrent();
    return true;
  }
  if (key == Qt::Key_Return || key == Qt::Key_Enter) {
    openSelected();
    return true;
  }
  return false;
}

void ProjectsPanel::setNativeEditor(std::function<bool(const QModelIndex&, const QString&)> openRow,
                                    std::function<void()> closeRow) {
  m_openNativeEditor = std::move(openRow);
  m_closeNativeEditor = std::move(closeRow);
}

void ProjectsPanel::finishNativeEditing(const QString& text, bool accepted) {
  if (!m_nativeEditing || !m_isEditing) {
    return;
  }
  m_nativeEditing = false;
  // What the tree's delegate does: the typed name into the row, then the
  // editor's end.
  if (accepted && m_editing.item != nullptr) {
    m_editing.item->setText(kName, text);
  }
  editingClosed(accepted);
}

bool ProjectsPanel::canDragRow(const QModelIndex& index) const {
  const RowType type = typeOf(m_tree->itemOf(index));
  return !m_isEditing && (type == RowType::Design || type == RowType::Folder || type == RowType::File);
}

bool ProjectsPanel::canDropRow(const QModelIndex& dragged, const QModelIndex& over) const {
  return dropTarget(m_tree->itemOf(dragged), m_tree->itemOf(over), nullptr);
}

void ProjectsPanel::dropRow(const QModelIndex& dragged, const QModelIndex& over) {
  if (QTreeWidgetItem* item = m_tree->itemOf(dragged)) {
    dropped(item, m_tree->itemOf(over));
  }
}

void ProjectsPanel::setNativeDragging(const QModelIndex& dragged, bool dragging) {
  if (m_nativeDragging == dragging) {
    return;
  }
  m_nativeDragging = dragging;
  if (dragging) {
    qInfo().noquote() << QStringLiteral("Projects panel: dragging %1")
                             .arg(loggedRowKey(keyOf(m_tree->itemOf(dragged))));
  } else {
    applyWaitingRows();
  }
}

// ---------------------------------------------------------------------------
// A design revealed from outside the panel (mitcad#174)

void ProjectsPanel::revealDesign(const QString& root, const QString& path) {
  if (root.isEmpty() || path.isEmpty()) {
    return;
  }
  m_revealDesignRoot = QDir::cleanPath(root);
  m_revealDesignPath = path;
  // Each rebuild ends with contentHeightChanged: the design is selected
  // once a read lists it.
  connect(this, &ProjectsPanel::contentHeightChanged, this, &ProjectsPanel::selectRevealedDesign,
          Qt::UniqueConnection);
  reveal(root);
  selectRevealedDesign();
}

void ProjectsPanel::selectRevealedDesign() {
  if (m_revealDesignPath.isEmpty() || m_building) {
    return;
  }
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (typeOf(item) != RowType::Design || pathOf(item) != m_revealDesignPath ||
        !sameRoot(rootOf(item), m_revealDesignRoot)) {
      continue;
    }
    m_revealDesignRoot.clear();
    m_revealDesignPath.clear();
    disconnect(this, &ProjectsPanel::contentHeightChanged, this, &ProjectsPanel::selectRevealedDesign);
    for (QTreeWidgetItem* up = item->parent(); up != nullptr; up = up->parent()) {
      up->setExpanded(true);
    }
    m_tree->setCurrentItem(item);
    m_tree->scrollToItem(item);
    return;
  }
}

} // namespace mitcad
