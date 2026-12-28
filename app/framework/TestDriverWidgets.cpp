// SPDX-License-Identifier: MIT
// Test steps for widgets and dialogs checked: texts and choices, the status message,
// properties, backgrounds and themes, the projects' layout, the tree's rename,
// popups, cards, widgets revealed, focused and invoked, a dialog's size and
// appearance.
// Split from TestDriver.cpp (mitcad#2173), so that a UI test depends on the
// step areas it uses; the steps are described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"
#include "Diagnostics.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdlib>
#include <limits>
#include <memory>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_TShape.hxx>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QAbstractScrollArea>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QHash>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QListWidget>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPixmap>
#include <QPointingDevice>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QShortcut>
#include <QRectF>
#include <QStringList>
#include <QStyle>
#include <QStyleHints>
#include <QStyleOptionComboBox>
#include <QStyleOptionMenuItem>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextEdit>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "MessageLog.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "WindowStyle.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

namespace mitcad {

using namespace testdriver;

namespace {

// The colour that covers most of a visible widget's area as its window
// draws it, the parents' backgrounds under it included (mitcad#1245: the
// Docked toolbar's surface under the ribbon's groups and beside Undo, not a
// style's own fill), with how many of the area's pixels have it; `missing`
// says why there is none (expect-widget-background, expect-widget-theme).
struct WidgetColor {
  QColor color;
  int count = 0;
  int total = 0;
  QString missing;
};

WidgetColor mostCommonColor(QWidget* top, QWidget* widget, const QString& widgetName) {
  WidgetColor result;
  if (top == nullptr || widget == nullptr || !widget->isVisible()) {
    result.missing = QStringLiteral("no visible widget %1").arg(widgetName);
    return result;
  }
  const QRect area =
      QRect(top->mapFromGlobal(widget->mapToGlobal(QPoint(0, 0))), widget->size()).intersected(top->rect());
  const QImage shot = area.isEmpty() ? QImage() : top->grab(area).toImage().convertToFormat(QImage::Format_RGB32);
  if (shot.isNull()) {
    result.missing = QStringLiteral("%1 has no area in its window").arg(widgetName);
    return result;
  }
  QHash<QRgb, int> counts;
  QRgb most = 0;
  for (int y = 0; y < shot.height(); ++y) {
    for (int x = 0; x < shot.width(); ++x) {
      const QRgb rgb = shot.pixel(x, y);
      const int count = ++counts[rgb];
      if (count > result.count) {
        most = rgb;
        result.count = count;
      }
    }
  }
  result.color = QColor(most);
  result.total = shot.width() * shot.height();
  return result;
}

const TestDriver::StepSpec kStepSpecs[] = {
    // A status message at a level; with more texts, a message with details
    // (mitcad#5787, as a send's warnings, mitcad#4397): its history row's
    // Details… opens Test Details, the message first, then those lines
    // under Warnings (logged `Test details: <line>`).
    {"test-status-message", 2, -1, TestDriver::kInputOfMain},
    {"expect-input-text", 2, 2, TestDriver::kIdle},
    // A Qt choice's shown option (mitcad#1868: a remembered choice).
    {"expect-choice-text", 2, 2, TestDriver::kIdle},
    {"reveal-widget", 1, 1, TestDriver::kInputOfMain},
    // The same in the window focus-dialog chose (mitcad#5577).
    {"dialog-reveal-widget", 1, 1, TestDriver::kInputOfTarget},
    {"focus-widget", 1, 1, TestDriver::kInputOfTarget},
    {"wheel-widget", 2, 2, TestDriver::kInputOfTarget},
    {"expect-clear-of-cube", 1, 1, TestDriver::kIdle},
    // The cube nested beside the toolbar panel's groups or below the rows
    // (mitcad#2872), optionally at the view's right edge.
    {"expect-cube-corner", 1, 2, TestDriver::kIdle},
    // The orientation cube's corner shown or hidden (mitcad#5428).
    {"expect-cube-shown", 1, 1, TestDriver::kIdle},
    {"expect-widget-property", 3, 3, TestDriver::kIdle},
    {"expect-widgets-disjoint", 2, 2, TestDriver::kIdle},
    {"expect-no-qt-popup", 0, 0, TestDriver::kIdle},
    {"expect-projects-layout", 1, 1, TestDriver::kIdle},
    {"expect-tree-rename", 1, 1, TestDriver::kIdle},
    {"collapse-card", 2, 2, TestDriver::kInputOfMain},
    {"expect-dialog-gone", 1, 1, TestDriver::kIdle},
    {"dialog-resize", 2, 2, TestDriver::kInputOfTarget},
    {"expect-dialog-appearance", 1, 1, TestDriver::kIdle},
    // The colour a widget shows as drawn in its window (mitcad#1245).
    {"expect-widget-background", 3, 3, TestDriver::kIdle},
    // Whether that colour is dark or light (mitcad#1282).
    {"expect-widget-theme", 2, 2, TestDriver::kIdle},
    // A named widget's invokable method, with one text or none: what a
    // window offers its tests where input cannot reach, such as a link on
    // the component browser's page (mitcad#1579).
    {"invoke-widget", 2, 3, TestDriver::kInputOfTarget},
    // The orientation cube's corner moved by its handle or with Space held,
    // and its place checked (mitcad#3347).
    {"drag-cube", 3, 5, TestDriver::kInputOfMain},
    {"expect-cube-place", 3, 4, TestDriver::kIdle},
    // Named widgets shown one below another in the order given, such as a
    // command's rows (mitcad#3729: Sheet Walls right below Operation).
    {"expect-widgets-in-order", 2, -1, TestDriver::kIdle},
    // A text field's text and selection, and the widget with the keyboard
    // (mitcad#4641: kept through a design switch).
    {"expect-text-selection", 3, 3, TestDriver::kIdle},
    {"expect-focus-widget", 1, 1, TestDriver::kIdle},
    // Two named widgets level (mitcad#5437): their tops, or the first's
    // middle on the second's first line of text.
    {"expect-widgets-level", 3, 3, TestDriver::kIdle},
    // The accent in the palettes and a menu's highlighted row (mitcad#5565).
    {"expect-accent-highlight", 0, 0, TestDriver::kIdle},
    // A named widget's property, as expect-widget-property reads it, kept
    // in a variable (mitcad#5596: a panel row's width before other rows
    // come and go), and no shown widget by a name (the rows a panel leaves
    // out), waiting a few seconds for one to go.
    {"capture-widget-property", 3, 3, TestDriver::kIdle},
    {"expect-no-widget", 1, 1, TestDriver::kIdle},
    // No text of a named widget and of those in it, their tooltips and their
    // drop-downs' choices included, matches (mitcad#7164).
    {"expect-texts-without", 2, 2, TestDriver::kIdle},
    // The object the system's input method talks to (mitcad#5556: Command
    // Search's field while it is open).
    {"expect-input-focus", 1, 1, TestDriver::kIdle},
    // Named widgets in one column (mitcad#5567): their left edges, right
    // edges or both at one x.
    {"expect-widgets-edges", 3, -1, TestDriver::kIdle},
    // A drop-down's shown option readable on its field, in the theme's text
    // colour (mitcad#5716: Extrude's drop-downs in the dark theme).
    {"expect-choice-readable", 2, 2, TestDriver::kIdle},
    // The window focus-dialog chose moved as a user drags it by its title
    // bar (mitcad#6043: Parameters onto a second screen): its frame's
    // top-left corner x and y from the top-left corner of the main window's
    // screen's available area, also onto another screen.
    {"dialog-move", 2, 2, TestDriver::kInputOfTarget},
    // A widget with the keyboard shows it with a ring in the accent
    // (mitcad#6317: a card's settings button).
    {"expect-focus-ring", 1, 1, TestDriver::kIdle},
};

// A menu whose rows' style options a step can make (expect-accent-highlight).
class ProbeMenu : public QMenu {
public:
  using QMenu::initStyleOption;
};

// The largest difference of two colours' channels.
int channelDistance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

// expect-accent-highlight's menu row (mitcad#5565): `menu`'s row `row`
// highlighted, drawn by the menu's style with the menu's palette, against
// the accent's band (paintRowBand, inset as IconSizeStyle insets a pop-up
// row) drawn on the same background. Empty when it is the band: the menu's
// colour at both edges, the band's right of the text and at its rounded
// corner; else what differs. `seen`: the colours compared.
QString menuRowBandProblem(ProbeMenu& menu, QAction* row, QString& seen) {
  menu.adjustSize();
  QStyleOptionMenuItem option;
  menu.initStyleOption(&option, row);
  option.rect = menu.actionGeometry(row);
  option.state |= QStyle::State_Selected | QStyle::State_Enabled | QStyle::State_Active;
  const QRect rect = option.rect;
  if (rect.width() <= 40 || rect.height() <= 8) {
    return QStringLiteral("the menu's row is only %1x%2").arg(rect.width()).arg(rect.height());
  }
  const QColor background = option.palette.color(QPalette::Window);
  const QSize size(std::max(menu.width(), rect.right() + 1), std::max(menu.height(), rect.bottom() + 1));
  QImage drawn(size, QImage::Format_ARGB32_Premultiplied);
  drawn.fill(background);
  {
    QPainter painter(&drawn);
    menu.style()->drawControl(QStyle::CE_MenuItem, &option, &painter, &menu);
  }
  QImage band(size, QImage::Format_ARGB32_Premultiplied);
  band.fill(background);
  {
    QPainter painter(&band);
    paintRowBand(&painter, QRectF(rect.left() + panel::kRowInset, rect.top() + 1,
                                  std::max(0, rect.width() - 2 * panel::kRowInset), rect.height() - 2));
  }
  const int mid = rect.center().y();
  const QPoint inside(rect.right() - 6, mid);
  const QPoint corner(rect.left() + panel::kRowInset, rect.top() + 1);
  seen = QStringLiteral("row %1x%2, band %3 (wanted %4), corner %5 (wanted %6), edges %7 and %8 on %9, highlight %10")
             .arg(rect.width())
             .arg(rect.height())
             .arg(drawn.pixelColor(inside).name(), band.pixelColor(inside).name(), drawn.pixelColor(corner).name(),
                  band.pixelColor(corner).name(), drawn.pixelColor(rect.left(), mid).name(),
                  drawn.pixelColor(rect.right(), mid).name(), background.name(),
                  option.palette.color(QPalette::Highlight).name());
  if (channelDistance(drawn.pixelColor(inside), band.pixelColor(inside)) > 8) {
    return QStringLiteral("the highlighted row is not the accent's band");
  }
  if (channelDistance(drawn.pixelColor(corner), band.pixelColor(corner)) > 8) {
    return QStringLiteral("the band's corner is not rounded as the accent's band");
  }
  if (channelDistance(drawn.pixelColor(rect.left(), mid), background) > 2 ||
      channelDistance(drawn.pixelColor(rect.right(), mid), background) > 2) {
    return QStringLiteral("the band reaches the menu's edges");
  }
  return QString();
}

// A widget's property as expect-widget-property and capture-widget-property
// give it: a size as WxH (an item view's iconSize, mitcad#1610); an icon as
// none or set (a dialog button's, mitcad#5569); others as QVariant gives
// them as text.
QString widgetPropertyText(const QVariant& value) {
  if (value.typeId() == QMetaType::QSize) {
    const QSize size = value.toSize();
    return QStringLiteral("%1x%2").arg(size.width()).arg(size.height());
  }
  if (value.typeId() == QMetaType::QIcon) {
    return value.value<QIcon>().isNull() ? QStringLiteral("none") : QStringLiteral("set");
  }
  return value.toString();
}

} // namespace

const TestDriver::StepArea TestDriver::kWidgetSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runWidgetStep};

void TestDriver::runWidgetStep(const QString& name, const QStringList& a, int line) {
  QWidget* mainWindow = m_main.data();
  // A regular expression argument.
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("expect-input-text")) {
    QRegularExpression re;
    if (!regex(a.at(1), re)) { return; }
    const QString id = QStringLiteral("input_") + a.at(0);
    whenReady([this, id, re] {
      if (mac::test::active()) { return mac::test::textMatches(id, re); }
      QWidget* window = m_main.data();
      const auto* input = window ? window->findChild<QLineEdit*>(id) : nullptr;
      if (input == nullptr && window != nullptr) {
        // A text field with a button beside it (InputDef::onButton): the
        // row's name is on the line holding both (mitcad#5836).
        if (const auto* line = window->findChild<QWidget*>(id)) {
          input = line->findChild<QLineEdit*>();
        }
      }
      if (input) {
        m_waitDetail = QStringLiteral("shown '%1'").arg(input->text());
      }
      if (input == nullptr && window != nullptr) {
        // A text box of several lines (mitcad#2029): its lines joined by \n.
        if (const auto* lines = window->findChild<QPlainTextEdit*>(id)) {
          m_waitDetail = QStringLiteral("shown '%1'").arg(lines->toPlainText());
          return re.match(lines->toPlainText()).hasMatch();
        }
      }
      return input && re.match(input->text()).hasMatch();
    }, 6, QStringLiteral("input %1 did not match %2").arg(a.at(0), a.at(1)));
  } else if (name == QLatin1String("expect-choice-text")) {
    // The option a panel's choice shows (its combo's text, or a wrapper's
    // child combo's), as the user reads it (mitcad#1868).
    QRegularExpression re;
    if (!regex(a.at(1), re)) { return; }
    const QString id = QStringLiteral("input_") + a.at(0);
    whenReady([this, id, re] {
      QWidget* window = m_main.data();
      QWidget* field = window ? window->findChild<QWidget*>(id) : nullptr;
      const QComboBox* combo = qobject_cast<QComboBox*>(field);
      if (!combo && field) { combo = field->findChild<QComboBox*>(); }
      if (combo) { m_waitDetail = QStringLiteral("shown '%1'").arg(combo->currentText()); }
      if (!combo && field && field->property("currentText").isValid()) {
        // A row of icon buttons (InputDef::choiceIcons, mitcad#4784): the
        // pressed button's label, which the panel keeps on the row.
        const QString shown = field->property("currentText").toString();
        m_waitDetail = QStringLiteral("pressed '%1'").arg(shown);
        return re.match(shown).hasMatch();
      }
      return combo && re.match(combo->currentText()).hasMatch();
    }, 6, QStringLiteral("choice %1 did not show %2").arg(a.at(0), a.at(1)));
  } else if (name == QLatin1String("test-status-message")) {
    // Exercise the ordinary status path without manufacturing a model
    // failure just to obtain an error's longer lifetime (mitcad#996).
    // Any level (mitcad#1040): hint, progress, info, success, warning, error.
    auto* window = qobject_cast<MainWindow*>(mainWindow);
    const QStringList levels = {QStringLiteral("hint"), QStringLiteral("progress"), QStringLiteral("info"),
                                QStringLiteral("success"), QStringLiteral("warning"), QStringLiteral("error")};
    if (window == nullptr || !levels.contains(a.at(0))) {
      fail(line, QStringLiteral("test-status-message requires %1 and the main window")
                     .arg(levels.join(QLatin1Char('|'))));
      return;
    }
    const NoticeLevel level = static_cast<NoticeLevel>(levels.indexOf(a.at(0)));
    if (a.size() > 2) {
      // Synthetic details (mitcad#5787): no send or slicer needed.
      MessageDetails details;
      details.window = QStringLiteral("Test Details");
      details.log = QStringLiteral("Test details");
      details.title = a.at(1);
      details.sections.append({QStringLiteral("Warnings"), a.mid(2)});
      window->showDetailedStatus(a.at(1), level, details);
    } else {
      window->showStatus(a.at(1), level);
    }
  } else if (name == QLatin1String("collapse-card")) {
    auto* card = m_main->findChild<GlassCard*>(a.at(0));
    if (!card || (a.at(1) != QLatin1String("true") && a.at(1) != QLatin1String("false"))) {
      fail(line, QStringLiteral("collapse-card needs a card name and true|false")); return;
    }
    if (card->isCollapsed() != (a.at(1) == QLatin1String("true"))) {
      card->findChild<QToolButton*>(QStringLiteral("cardChevron"))->click();
    }
  } else if (name == QLatin1String("expect-projects-layout")) {
    whenReady([this, a] {
      auto* projects = m_main->findChild<QWidget*>(QStringLiteral("projectsDock"));
      auto* browser = m_main->findChild<QWidget*>(QStringLiteral("browserDock"));
      auto* tree = m_main->findChild<QTreeWidget*>(QStringLiteral("projectsTree"));
      if (!projects || !browser || !tree || !projects->isVisible() || !browser->isVisible() ||
          tree->topLevelItemCount() != a.at(0).toInt()) {
        m_waitDetail = QStringLiteral("missing or hidden panels, or unexpected project count");
        return false;
      }
      const QRect actual(projects->mapToGlobal(QPoint()), projects->size());
      const QRect next(browser->mapToGlobal(QPoint()), browser->size());
      const QRect host(m_main->mapToGlobal(QPoint()), m_main->size());
      if (!host.contains(actual) || !host.contains(next)) {
        m_waitDetail = QStringLiteral("Projects or Browser extends outside the main window");
        return false;
      }
      auto* card = qobject_cast<GlassCard*>(projects);
      auto* browserCard = qobject_cast<GlassCard*>(browser);
      if (!card) {
        auto* browserRows = browser->findChild<QTreeWidget*>();
        for (QTreeWidget* rows : {tree, browserRows}) {
          if (!rows || rows->viewport()->height() < std::max(rows->fontMetrics().height() + 6,
                                                            rows->sizeHintForRow(0))) {
            // The window against its own minimum and the screen: a window
            // server that keeps the frame on a short screen leaves the
            // stacked docks less than their minimum.
            const QWidget* top = m_main->window();
            const QSize lowest = top->minimumSizeHint().expandedTo(top->minimumSize());
            const QSize room = top->screen() != nullptr ? top->screen()->availableGeometry().size() : QSize();
            m_waitDetail = QStringLiteral("a docked tree cannot show one complete row: '%1' viewport %2 high, "
                                          "row %3; window %4x%5 (frame %6 high), minimum %7x%8, screen available %9x%10")
                               .arg(rows ? rows->objectName() : QStringLiteral("browser rows missing"))
                               .arg(rows ? rows->viewport()->height() : -1)
                               .arg(rows ? std::max(rows->fontMetrics().height() + 6, rows->sizeHintForRow(0)) : -1)
                               .arg(top->width()).arg(top->height()).arg(top->frameGeometry().height())
                               .arg(lowest.width()).arg(lowest.height()).arg(room.width()).arg(room.height());
            return false;
          }
        }
      }
      qInfo() << "Projects layout: actual" << actual << "browser" << next
              << "slot" << (card ? card->slot() : QRect()) << "minimum" << projects->minimumSize();
      if (actual.intersects(next) || actual.bottom() >= next.top()) {
        m_waitDetail = QStringLiteral("Projects bottom %1 reaches Browser top %2")
            .arg(actual.bottom()).arg(next.top());
        return false;
      }
      if (card && (!browserCard || card->slot().size() != card->size() ||
                   card->slot().intersects(browserCard->slot()) ||
                   card->parentWidget()->mapToGlobal(card->slot().topLeft()) != actual.topLeft())) {
        m_waitDetail = QStringLiteral("actual card bounds differ from their slots");
        return false;
      }
      auto* toolbar = m_main->findChild<QToolBar*>(QStringLiteral("projectsToolbar"));
      if (!toolbar || ((!card || !card->isCollapsed()) &&
          (toolbar->height() < toolbar->sizeHint().height() || !actual.contains(
              QRect(toolbar->mapToGlobal(QPoint()), toolbar->size()))))) {
        m_waitDetail = QStringLiteral("toolbar height %1, preferred %2, Projects height %3")
            .arg(toolbar ? toolbar->height() : -1).arg(toolbar ? toolbar->sizeHint().height() : -1)
            .arg(projects->height());
        return false;
      }
      if (!card || !card->isCollapsed()) {
        for (auto* button : toolbar->findChildren<QToolButton*>()) {
          if (button->isVisible() && !toolbar->rect().contains(QRect(
                  button->mapTo(toolbar, QPoint()), button->size()))) {
            m_waitDetail = QStringLiteral("toolbar clips visible button '%1'").arg(button->objectName());
            return false;
          }
        }
      }
      qInfo() << "Projects layout: passed, projects" << tree->topLevelItemCount()
              << "DPR" << projects->devicePixelRatioF();
      return true;
    }, 6, QStringLiteral("Projects/Browser overlap, stale slot, clipped toolbar or project rows not loaded"));
  } else if (name == QLatin1String("expect-tree-rename")) {
    whenReady([this, a] {
      QStringList observed;
      const auto rectText = [](const QRect& rect) {
        return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
      };
      for (QLineEdit* editor : m_main->findChildren<QLineEdit*>(QStringLiteral("treeRenameEditor"))) {
        observed << QStringLiteral("'%1' selected '%2' visible %3")
                        .arg(editor->text(), editor->selectedText()).arg(editor->isVisible());
        if (!editor->isVisible() || editor->text() != a.at(0)) continue;
        m_waitDetail = QStringLiteral("editor '%1', selected '%2', rect %3")
                           .arg(editor->text(), editor->selectedText(), rectText(editor->geometry()));
        const auto reject = [this](const QString& reason) {
          m_waitDetail += QStringLiteral("; %1").arg(reason);
          return false;
        };
        auto* tree = qobject_cast<QTreeWidget*>(editor->parentWidget()->parentWidget());
        if (!tree) return reject(QStringLiteral("editor is not a tree viewport child"));
        const QModelIndex index = tree->currentIndex();
        m_waitDetail += QStringLiteral("; current row %1 column %2 value '%3'")
                            .arg(index.row()).arg(index.column()).arg(index.data().toString());
        auto* delegate = dynamic_cast<TreeItemDelegate*>(tree->itemDelegateForIndex(index));
        if (!delegate) return reject(QStringLiteral("no shared tree delegate"));
        if (!delegate->editing(index)) return reject(QStringLiteral("current index has no tracked editor"));
        if (editor->hasFrame()) return reject(QStringLiteral("editor has a native line-edit frame"));
        if (!editor->testAttribute(Qt::WA_OpaquePaintEvent)) return reject(QStringLiteral("editor lacks opaque paint attribute"));
        if (editor->palette().color(QPalette::Base).alpha() != 255) {
          return reject(QStringLiteral("editor Base alpha %1").arg(editor->palette().color(QPalette::Base).alpha()));
        }
        if (editor->selectedText() != editor->text()) return reject(QStringLiteral("editor text is not fully selected"));
        for (QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
          const QPalette colors = editor->palette();
          const QPalette application = QApplication::palette();
          for (QPalette::ColorRole role : {QPalette::Text, QPalette::Highlight, QPalette::HighlightedText}) {
            if (colors.color(group, role) != application.color(group, role)) {
              return reject(QStringLiteral("palette group %1 role %2: %3 instead of platform editor colour %4")
                                .arg(int(group)).arg(int(role))
                                .arg(colors.color(group, role).name(QColor::HexArgb),
                                     application.color(group, role).name(QColor::HexArgb)));
            }
          }
          if (colors.color(group, QPalette::Highlight).alpha() == 0) {
            return reject(QStringLiteral("palette group %1 has a transparent text-selection background").arg(int(group)));
          }
        }
        QStyleOptionViewItem cell;
        cell.initFrom(tree);
        cell.widget = tree;
        cell.rect = tree->visualRect(index);
        cell.font = tree->font();
        cell.fontMetrics = QFontMetrics(cell.font);
        cell.decorationSize = tree->iconSize();
        cell.state |= QStyle::State_Selected;
        // The editor must stay inside its row and cover the original name,
        // including the Browser's custom icon/bulb text margin.
        const QRect nameInk = delegate->nameTextRect(cell, index);
        const int editorTextLeft = editor->x() + editor->textMargins().left();
        m_waitDetail += QStringLiteral("; row %1, name ink %2, editor text left %3, font height %4")
                            .arg(rectText(cell.rect), rectText(nameInk)).arg(editorTextLeft).arg(cell.fontMetrics.height());
        if (!cell.rect.contains(editor->geometry())) return reject(QStringLiteral("editor extends outside its row"));
        if (editor->height() < cell.fontMetrics.height()) return reject(QStringLiteral("editor is shorter than the font"));
        if (nameInk.isEmpty()) return reject(QStringLiteral("old name ink rectangle is empty"));
        if (!editor->geometry().contains(nameInk)) return reject(QStringLiteral("editor does not cover the old name ink rectangle"));
        if (std::abs(editorTextLeft - nameInk.left()) > 2) return reject(QStringLiteral("editor text is horizontally misaligned"));
        const auto painted = [&](const QColor& ink) {
          QImage image(tree->viewport()->size(), QImage::Format_ARGB32_Premultiplied);
          image.fill(Qt::transparent);
          QPainter painter(&image);
          QStyleOptionViewItem option = cell;
          option.palette.setColor(QPalette::Text, ink);
          option.palette.setColor(QPalette::HighlightedText, ink);
          delegate->paint(&painter, option, index);
          return image;
        };
        // Changing only the text ink must not change a single row pixel:
        // the delegate must omit the old name while the editor is active.
        if (painted(Qt::magenta) != painted(Qt::green)) {
          return reject(QStringLiteral("delegate painting changes with text ink while the editor is open"));
        }
        QImage cover(editor->size(), QImage::Format_ARGB32_Premultiplied);
        cover.fill(Qt::transparent);
        editor->render(&cover);
        for (int y = 0; y < cover.height(); ++y) {
          for (int x = 0; x < cover.width(); ++x) {
            if (cover.pixelColor(x, y).alpha() != 255) {
              return reject(QStringLiteral("editor pixel %1,%2 has alpha %3")
                                .arg(x).arg(y).arg(cover.pixelColor(x, y).alpha()));
            }
          }
        }
        qInfo() << "Tree rename: passed" << editor->text() << editor->geometry() << "covers" << nameInk
                << "DPR" << editor->devicePixelRatioF();
        return true;
      }
      m_waitDetail = QStringLiteral("no visible editor with text '%1'; found %2").arg(a.at(0), observed.join(QStringLiteral(" | ")));
      return false;
    }, 6, QStringLiteral("rename editor is missing, translucent, misplaced, unselected or paints the old name"));
  } else if (name == QLatin1String("expect-no-qt-popup")) {
    QWidget* popup = QApplication::activePopupWidget();
    if (popup == nullptr) {
      for (QWidget* candidate : QApplication::topLevelWidgets()) {
        if (candidate->isVisible() && candidate->windowType() == Qt::Popup) {
          popup = candidate;
          break;
        }
      }
    }
    if (popup != nullptr) {
      fail(line, QStringLiteral("Qt popup '%1' (%2) owns input or remains logically visible")
                     .arg(popup->objectName(), QString::fromLatin1(popup->metaObject()->className())));
    }
  } else if (name == QLatin1String("expect-clear-of-cube")) {
    // expect-clear-of-cube <object-name>: wait until that visible widget
    // (a floating card) lies clear of the orientation cube's corner
    // (mitcad#2071: below a larger cube without a window resize); at the
    // corner's default place also clear of the axis triad's letters X, Y
    // and Z as the camera shows them (mitcad#5669: the X letter under the
    // card on the upper right).
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName] {
          auto* window = qobject_cast<MainWindow*>(m_main.data());
          QWidget* widget = namedWidget(m_main.data(), widgetName);
          if (window == nullptr || widget == nullptr || !widget->isVisible()) {
            m_waitDetail = QStringLiteral("no visible %1").arg(widgetName);
            return false;
          }
          OcctViewer& view = window->viewer();
          const QRect cube = view.overlayCubeArea();
          const QRect card(view.mapFromGlobal(widget->mapToGlobal(QPoint(0, 0))), widget->size());
          m_waitDetail = QStringLiteral("%1 %2,%3 %4x%5, the cube's corner %6,%7 %8x%9")
                             .arg(widgetName)
                             .arg(card.x())
                             .arg(card.y())
                             .arg(card.width())
                             .arg(card.height())
                             .arg(cube.x())
                             .arg(cube.y())
                             .arg(cube.width())
                             .arg(cube.height());
          QStringList under;
          if (view.cubePlace().isDefault()) {
            for (const auto& [letter, box] : view.cubeAxisLetterBoxes()) {
              if (QRectF(card).intersects(box)) {
                under << QStringLiteral("%1 at %2,%3").arg(letter).arg(box.x(), 0, 'f', 0).arg(box.bottom(), 0, 'f', 0);
              }
            }
          }
          if (!under.isEmpty()) {
            m_waitDetail += QStringLiteral(", the axis letters under it: %1").arg(under.join(QStringLiteral(", ")));
          }
          return !card.intersects(cube) && under.isEmpty();
        },
        6, QStringLiteral("%1 is not clear of the orientation cube").arg(widgetName),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: clear of the cube: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-cube-shown")) {
    // expect-cube-shown true|false (mitcad#5428): wait until the main
    // window's orientation cube is shown or hidden as Show the orientation
    // cube says. Hidden: no part of its corner (Home button, arrows, Pan
    // and Zoom, handle) is shown, its area is empty, and the middle of the
    // square it would take and the Home button's place neither pick the
    // cube nor are covered (a click there reaches the model). Shown: the
    // area is the corner's square again, with the Home button and the Pan
    // and Zoom controls in it.
    const QString wantedText = a.at(0);
    if (wantedText != QLatin1String("true") && wantedText != QLatin1String("false")) {
      fail(line, QStringLiteral("expect-cube-shown true|false"));
      return;
    }
    const bool wanted = wantedText == QLatin1String("true");
    whenReady(
        [this, wanted] {
          auto* main = qobject_cast<MainWindow*>(m_main.data());
          if (main == nullptr) {
            m_waitDetail = QStringLiteral("no main window");
            return false;
          }
          OcctViewer& view = main->viewer();
          const QRect area = view.overlayCubeArea();
          const QRect square = view.cubePlacement().square;
          QStringList shownParts;
          for (const QString& part :
               {QStringLiteral("viewHome"), QStringLiteral("orientationCubeHandle"),
                QStringLiteral("orientationCubePan"), QStringLiteral("orientationCubeZoom"),
                QStringLiteral("orientationCube_up"), QStringLiteral("orientationCube_down"),
                QStringLiteral("orientationCube_left"), QStringLiteral("orientationCube_right"),
                QStringLiteral("orientationCube_cw"), QStringLiteral("orientationCube_ccw")}) {
            QWidget* widget = namedWidget(&view, part);
            if (widget != nullptr && widget->isVisible()) {
              shownParts << part;
            }
          }
          bool ok = view.cubeShown() == wanted;
          QString detail = QStringLiteral("cube %1, area %2,%3 %4x%5, corner %6,%7 %8x%9, shown parts: %10")
                               .arg(view.cubeShown() ? QStringLiteral("shown") : QStringLiteral("hidden"))
                               .arg(area.x())
                               .arg(area.y())
                               .arg(area.width())
                               .arg(area.height())
                               .arg(square.x())
                               .arg(square.y())
                               .arg(square.width())
                               .arg(square.height())
                               .arg(shownParts.isEmpty() ? QStringLiteral("none") : shownParts.join(QLatin1Char(' ')));
          if (wanted) {
            QWidget* home = namedWidget(&view, QStringLiteral("viewHome"));
            ok = ok && area == square && home != nullptr && home->isVisible() &&
                 area.contains(home->geometry()) && shownParts.contains(QStringLiteral("orientationCubePan")) &&
                 shownParts.contains(QStringLiteral("orientationCubeZoom"));
          } else {
            ok = ok && area.isEmpty() && view.movedCubeArea().isEmpty() && shownParts.isEmpty();
            if (ok) {
              // Where the cube and its Home button would be.
              QWidget* home = namedWidget(&view, QStringLiteral("viewHome"));
              std::vector<QPointF> places{QPointF(square.center())};
              if (home != nullptr) {
                places.emplace_back(QRectF(home->geometry()).center());
              }
              for (const QPointF& place : places) {
                if (view.isOnOrientationCube(place) || view.isCovered(place)) {
                  ok = false;
                  detail += QStringLiteral(", %1,%2 still taken").arg(place.x()).arg(place.y());
                }
              }
            }
          }
          m_waitDetail = detail;
          return ok;
        },
        6, wanted ? QStringLiteral("the orientation cube is not shown") : QStringLiteral("the orientation cube is not hidden"),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: orientation cube: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-cube-corner")) {
    // expect-cube-corner nested|below (mitcad#2872, mitcad#3093): wait
    // until the orientation cube's corner is nested in the toolbar panel's
    // upper right corner (Compact view: above the view's free area, in the
    // panel's cut-out, the command search left of it in the tab row) or
    // below the rows (at the free area's top, the panel not cut); either
    // way no part of it is where
    // the toolbar panel ("ribbon") takes the mouse. With `at-right` also
    // at the view's right edge: no upper right card pushed it toward the
    // view's middle (mitcad#2872, GitHub mitcad/Mitcad#916's second
    // picture; for a window without a panel on the right edge).
    const QString wanted = a.at(0);
    const bool atRight = a.size() > 1;
    if ((wanted != QLatin1String("nested") && wanted != QLatin1String("below")) ||
        (atRight && a.at(1) != QLatin1String("at-right"))) {
      fail(line, QStringLiteral("expect-cube-corner nested|below [at-right]"));
      return;
    }
    whenReady(
        [this, wanted, atRight] {
          auto* window = qobject_cast<MainWindow*>(m_main.data());
          if (window == nullptr) {
            m_waitDetail = QStringLiteral("no main window");
            return false;
          }
          OcctViewer& view = window->viewer();
          const QRect cube = view.overlayCubeArea();
          const int freeTop = view.overlayInsets().top();
          const bool nested = cube.top() < freeTop;
          bool clear = true;
          QWidget* ribbon = namedWidget(m_main.data(), QStringLiteral("ribbon"));
          if (ribbon != nullptr && ribbon->isVisible()) {
            const QRect inRibbon(ribbon->mapFromGlobal(view.mapToGlobal(cube.topLeft())), cube.size());
            const QRegion taken = ribbon->mask().isEmpty() ? QRegion(ribbon->rect()) : ribbon->mask();
            clear = (taken & inRibbon).isEmpty();
          }
          const bool right = cube.right() == view.width() - 1;
          // Compact view (mitcad#3093): nested, the command search stands
          // left of the cube in the tab row, the cube beside it (its top
          // no lower than the search's); below, the panel is not cut.
          bool beside = true;
          QString searchAt = QStringLiteral("no search field");
          QWidget* search = namedWidget(m_main.data(), QStringLiteral("ribbonSearch"));
          if (search != nullptr && search->isVisible()) {
            const QRect inView(view.mapFromGlobal(search->mapToGlobal(QPoint(0, 0))), search->size());
            beside = inView.right() < cube.left() && cube.top() <= inView.top();
            searchAt = QStringLiteral("search %1,%2 %3x%4").arg(inView.x()).arg(inView.y()).arg(inView.width()).arg(
                inView.height());
          }
          const bool cut = ribbon != nullptr && ribbon->isVisible() && !ribbon->mask().isEmpty();
          m_waitDetail = QStringLiteral("cube %1,%2 %3x%4, free area top %5, %6, %7, %8 (view %9 wide)")
                             .arg(cube.x())
                             .arg(cube.y())
                             .arg(cube.width())
                             .arg(cube.height())
                             .arg(freeTop)
                             .arg(nested ? QStringLiteral("nested") : QStringLiteral("below"))
                             .arg(clear ? QStringLiteral("clear of the toolbar panel")
                                        : QStringLiteral("under the toolbar panel"))
                             .arg(right ? QStringLiteral("at the right edge") : QStringLiteral("left of the right edge"))
                             .arg(view.width()) +
                         QStringLiteral(", %1, %2, panel %3")
                             .arg(searchAt)
                             .arg(beside ? QStringLiteral("left of the cube") : QStringLiteral("not left of the cube"))
                             .arg(cut ? QStringLiteral("cut") : QStringLiteral("whole"));
          const bool placed = wanted == QLatin1String("nested") ? nested && beside && cut : !nested && !cut;
          return clear && placed && (!atRight || right);
        },
        6, QStringLiteral("the orientation cube's corner is not %1").arg(wanted),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: cube corner: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-widget-property")) {
    QWidget* window = targetWindow();
    // The window itself (a popup that has the keys, as invoke-widget takes
    // it, mitcad#3803), or a widget in it.
    QObject* widget = window != nullptr && window->objectName() == a.at(0) ? window : namedWidget(window, a.at(0));
    const QVariant value = widget ? widget->property(a.at(1).toUtf8().constData()) : QVariant();
    const QString text = widgetPropertyText(value);
    if (!value.isValid() || text != a.at(2)) {
      fail(line, QStringLiteral("widget %1.%2 is '%3', expected '%4'").arg(a.at(0), a.at(1), text, a.at(2)));
    }
  } else if (name == QLatin1String("expect-widgets-disjoint")) {
    auto* first = qobject_cast<QWidget*>(namedWidget(targetWindow(), a.at(0)));
    auto* second = qobject_cast<QWidget*>(namedWidget(targetWindow(), a.at(1)));
    if (first == nullptr || second == nullptr || !first->isVisible() || !second->isVisible()) {
      fail(line, QStringLiteral("both widgets must be visible: %1 and %2").arg(a.at(0), a.at(1)));
    } else if (QRect(first->mapToGlobal(QPoint()), first->size()).intersects(
                   QRect(second->mapToGlobal(QPoint()), second->size()))) {
      fail(line, QStringLiteral("%1 and %2 overlap in the window").arg(a.at(0), a.at(1)));
    }
  } else if (name == QLatin1String("expect-widget-background")) {
    // The colour that covers most of a visible widget's area as its window
    // draws it (mostCommonColor).
    const QColor wanted(a.at(1));
    bool number = false;
    const int tolerance = a.at(2).toInt(&number);
    if (!wanted.isValid() || !number || tolerance < 0) {
      fail(line, QStringLiteral("expect-widget-background <object-name> <#rrggbb> <tolerance>"));
      return;
    }
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName, wanted, tolerance] {
          const WidgetColor most = mostCommonColor(topWindow(), namedWidget(m_main.data(), widgetName), widgetName);
          if (!most.missing.isEmpty()) {
            m_waitDetail = most.missing;
            return false;
          }
          const QColor& seen = most.color;
          const int off = std::abs(seen.red() - wanted.red()) + std::abs(seen.green() - wanted.green()) +
                          std::abs(seen.blue() - wanted.blue());
          m_waitDetail = QStringLiteral("%1 %2 (%3 of %4 pixels), wanted %5, off by %6")
                             .arg(widgetName, seen.name())
                             .arg(most.count)
                             .arg(most.total)
                             .arg(wanted.name())
                             .arg(off);
          return off <= tolerance;
        },
        6, QStringLiteral("the background of %1 is not %2").arg(a.at(0), a.at(1)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: widget background %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-widget-theme")) {
    // Whether that colour is a dark or a light one, as isDarkPalette decides
    // on a window (lightness below 128): the Start page and the Browser in
    // Windows 10's dark app mode (mitcad#1282), whatever colour exactly.
    const bool dark = a.at(1) == QLatin1String("dark");
    if (!dark && a.at(1) != QLatin1String("light")) {
      fail(line, QStringLiteral("expect-widget-theme <object-name> dark|light"));
      return;
    }
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName, dark] {
          const WidgetColor most = mostCommonColor(topWindow(), namedWidget(m_main.data(), widgetName), widgetName);
          if (!most.missing.isEmpty()) {
            m_waitDetail = most.missing;
            return false;
          }
          const bool seenDark = most.color.lightness() < 128;
          m_waitDetail = QStringLiteral("%1 %2 (%3 of %4 pixels), lightness %5: %6")
                             .arg(widgetName, most.color.name())
                             .arg(most.count)
                             .arg(most.total)
                             .arg(most.color.lightness())
                             .arg(seenDark ? QStringLiteral("dark") : QStringLiteral("light"));
          return seenDark == dark;
        },
        6, QStringLiteral("the background of %1 is not %2").arg(a.at(0), a.at(1)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: widget theme %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-dialog-gone")) {
    QRegularExpression re;
    if (!regex(a.at(0), re)) return;
    whenReady([this, re] {
      for (QWidget* widget : QApplication::topLevelWidgets()) {
        if (widget != m_main.data() && widget != topWindow() && widget->isVisible() && dialogMatches(widget, re)) {
          return false;
        }
      }
      return true;
    }, 6, QStringLiteral("a window matching '%1' remains visible").arg(a.at(0)));
  } else if (name == QLatin1String("reveal-widget") || name == QLatin1String("dialog-reveal-widget")) {
    // A control can be visible in Qt yet clipped by a floating card's
    // scroll viewport. Reveal the identified control before a script
    // waits for its current place, without clicking a stale coordinate.
    // dialog-reveal-widget: in the window focus-dialog chose, such as a
    // dialog's form scrolled to its lower sections for a picture
    // (mitcad#5577).
    const QPointer<QWidget> scope =
        name == QLatin1String("dialog-reveal-widget") ? targetWindow() : static_cast<QWidget*>(m_main.data());
    whenReady([this, a, scope] {
      // Revealing is not input: a disabled relation still has a place in
      // the palette. Only subsequent input requires an enabled control.
      QWidget* widget = namedWidget(scope.data(), a.at(0));
      if (widget == nullptr || !widget->isVisible()) {
        QStringList candidates;
        if (!scope.isNull()) {
          for (QWidget* candidate : scope->findChildren<QWidget*>(a.at(0))) {
            candidates << QStringLiteral("%1 visible=%2 enabled=%3")
                              .arg(QString::fromLatin1(candidate->metaObject()->className()))
                              .arg(candidate->isVisible()).arg(candidate->isEnabled());
          }
        }
        m_waitDetail = QStringLiteral("no unique visible widget; candidates: %1")
                           .arg(candidates.join(QStringLiteral("; ")));
        return false;
      }
      for (QWidget* parent = widget->parentWidget(); parent; parent = parent->parentWidget()) {
        if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
          scroll->ensureWidgetVisible(widget);
        }
      }
      // The centre inside every ancestor's rectangle: visibleRegion() leaves
      // out what opaque children cover, so a list's own viewport made its
      // centre count as hidden (0.85.0-rc2's Hole panel on Windows).
      bool inView = !widget->visibleRegion().isEmpty();
      for (QWidget* clip = widget->parentWidget(); inView && clip; clip = clip->parentWidget()) {
        inView = clip->rect().contains(widget->mapTo(clip, widget->rect().center()));
        if (clip->isWindow()) break;
      }
      m_waitDetail = QStringLiteral("visible=%1 enabled=%2 center in visible region=%3; size %4x%5")
                         .arg(widget->isVisible()).arg(widget->isEnabled()).arg(inView)
                         .arg(widget->width()).arg(widget->height());
      return inView;
    }, 6, QStringLiteral("named widget '%1' is not in view").arg(a.at(0)), [a] {
      qDebug().noquote() << QStringLiteral("TestDriver: revealed widget '%1'").arg(a.at(0));
    });
  } else if (name == QLatin1String("focus-widget")) {
    QWidget* window = QApplication::activePopupWidget();
    if (!window) window = targetWindow();
    QWidget* widget = namedWidget(window, a.at(0), true);
    const auto describe = [](const QWidget* value) {
      if (value == nullptr) return QStringLiteral("none");
      const QRect rect = value->geometry();
      return QStringLiteral("%1 name='%2' title='%3' visible=%4 hidden=%5 enabled=%6 rect=%7,%8 %9x%10")
          .arg(QString::fromLatin1(value->metaObject()->className()), value->objectName(), value->windowTitle())
          .arg(value->isVisible()).arg(value->isHidden()).arg(value->isEnabled())
          .arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
    };
    // Record the real lookup context before changing focus. A floating
    // command card, a still-active combo popup and a hidden duplicate field
    // otherwise all reduce to the same unhelpful "no visible widget" error.
    qInfo().noquote() << QStringLiteral("Qt field focus context: id='%1'; popup={%2}; active={%3}; target={%4}; search={%5}")
        .arg(a.at(0), describe(QApplication::activePopupWidget()), describe(QApplication::activeWindow()),
             describe(targetWindow()), describe(window));
    int candidates = 0;
    for (QWidget* candidate : QApplication::allWidgets()) {
      if (candidate->objectName() != a.at(0)) continue;
      ++candidates;
      QStringList ancestry;
      for (QWidget* parent = candidate->parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
        ancestry << describe(parent);
      }
      qInfo().noquote() << QStringLiteral("Qt field focus candidate: selected=%1; field={%2}; window={%3}; host={%4}; parents=[%5]")
          .arg(candidate == widget).arg(describe(candidate), describe(candidate->window()),
               describe(GlassCard::hostWindow(candidate)), ancestry.join(QStringLiteral("; ")));
    }
    if (candidates == 0) qInfo().noquote() << QStringLiteral("Qt field focus candidate: none for '%1'").arg(a.at(0));
    if (!widget || !widget->isVisible() || !widget->isEnabled()) {
      fail(line, QStringLiteral("no unique visible enabled widget '%1'").arg(a.at(0))); return;
    }
    m_dialog = widget->window();
    widget->setFocus(Qt::TabFocusReason);
  } else if (name == QLatin1String("wheel-widget")) {
    bool parsed = false;
    const int notches = a.at(1).toInt(&parsed);
    QWidget* widget = namedWidget(targetWindow(), a.at(0), true);
    if (!parsed || widget == nullptr) {
      fail(line, QStringLiteral("wheel-widget needs a visible widget and a notch count: '%1' '%2'")
                     .arg(a.at(0), a.at(1)));
      return;
    }
    for (QWidget* parent = widget->parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
      if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
        scroll->ensureWidgetVisible(widget);
      }
    }
    const QPoint center = widget->rect().center();
    // The child under the pointer gets the wheel, and is what must be in
    // view: visibleRegion() leaves out what opaque children cover, so a
    // list's own viewport made the list's centre count as hidden
    // (mitcad#6793).
    QWidget* target = widget->childAt(center);
    if (target == nullptr) target = widget;
    if (!target->visibleRegion().contains(target->mapFrom(widget, center))) {
      fail(line, QStringLiteral("the center of '%1' is out of view").arg(a.at(0)));
      return;
    }
    sendWheelTo(target, widget->mapToGlobal(center), notches, Qt::NoModifier);
  } else if (name == QLatin1String("dialog-resize")) {
    double width = 0;
    double height = 0;
    QWidget* window = targetWindow();
    if (!window || window == m_main.data() || !toNumber(a.at(0), width) || !toNumber(a.at(1), height) ||
        width < 300 || height < 200 || width > 3000 || height > 2000) {
      fail(line, QStringLiteral("dialog-resize requires a focused dialog and width 300..3000, height 200..2000"));
      return;
    }
    window->resize(qRound(width), qRound(height));
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else if (name == QLatin1String("invoke-widget")) {
    const QPointer<QWidget> window = targetWindow();
    const QString widgetName = a.at(0);
    const QByteArray method = a.at(1).toUtf8();
    const QString text = a.size() > 2 ? a.at(2) : QString();
    const bool withText = a.size() > 2;
    whenReady([this, window, widgetName] {
      if (window.isNull()) {
        return false;
      }
      // The window itself, or a widget in it.
      m_found = window->objectName() == widgetName ? window.data() : namedWidget(window.data(), widgetName);
      return !m_found.isNull();
    }, 6, QStringLiteral("no widget named %1").arg(widgetName), [this, line, method, text, withText] {
      const bool invoked = withText ? QMetaObject::invokeMethod(m_found.data(), method.constData(), Q_ARG(QString, text))
                                    : QMetaObject::invokeMethod(m_found.data(), method.constData());
      if (!invoked) {
        fail(line, QStringLiteral("%1 has no invokable %2").arg(m_found->objectName(), QString::fromUtf8(method)));
      }
    });
  } else if (name == QLatin1String("expect-dialog-appearance")) {
    const bool dark = a.at(0) == QStringLiteral("dark");
    if (!dark && a.at(0) != QStringLiteral("light")) {
      fail(line, QStringLiteral("expect-dialog-appearance light|dark")); return;
    }
    whenReady([this, dark] {
      QWidget* window = targetWindow();
      if (!window || !window->isVisible()) return false;
      const QPalette palette = window->palette();
      const QColor background = palette.color(QPalette::Window);
      const QColor text = palette.color(QPalette::WindowText);
      const double ratio = window->devicePixelRatioF();
      m_waitDetail = QStringLiteral("actual dialog palette window %1, text %2, device scale %3")
                         .arg(background.name(), text.name()).arg(ratio);
      const double minimumScale = qEnvironmentVariableIntValue("MITCAD_UI_REQUIRE_RETINA") == 1 ? 2 : 1;
      const bool matches = isDarkPalette(palette) == dark &&
          (dark ? text.lightness() > background.lightness() : text.lightness() < background.lightness()) &&
          ratio >= minimumScale;
      if (matches) qDebug().noquote() << "TestDriver:" << m_waitDetail;
      return matches;
    }, 6, QStringLiteral("dialog did not adopt the %1 appearance at the required scale").arg(a.at(0)));
  } else if (name == QLatin1String("drag-cube") || name == QLatin1String("expect-cube-place")) {
    // The orientation cube's place (mitcad#3347): <anchor> <dx> <dy>.
    CubePlace wanted;
    bool dxRead = false;
    bool dyRead = false;
    wanted.dx = a.at(1).toInt(&dxRead);
    wanted.dy = a.at(2).toInt(&dyRead);
    const QString option = a.size() > 3 ? a.at(3) : QString();
    const bool drag = name == QLatin1String("drag-cube");
    const bool optionRead = option.isEmpty() ||
                            (drag ? option == QLatin1String("handle") || option == QLatin1String("space")
                                  : option == QLatin1String("clamped") || option == QLatin1String("moved-off") ||
                                        option == QLatin1String("kept-clear"));
    // A drag ended by Esc before its release (mitcad#3453): the corner goes
    // back where it was.
    const bool cancel = drag && a.size() > 4 && a.at(4) == QLatin1String("cancel");
    const bool endRead = a.size() <= 4 || cancel;
    if (!cubeAnchorFromName(a.at(0), wanted.anchor) || !dxRead || !dyRead || wanted.dx < 0 || wanted.dy < 0 ||
        !optionRead || !endRead || (cancel && option.isEmpty())) {
      fail(line, drag ? QStringLiteral("drag-cube top-left|top-right|bottom-left|bottom-right <dx> <dy> "
                                       "[handle|space [cancel]]")
                      : QStringLiteral("expect-cube-place top-left|top-right|bottom-left|bottom-right <dx> <dy> "
                                       "[clamped|moved-off|kept-clear]"));
      return;
    }
    auto* window = qobject_cast<MainWindow*>(m_main.data());
    QWidget* top = topWindow();
    if (window == nullptr || top == nullptr) {
      fail(line, QStringLiteral("no main window"));
      return;
    }
    if (drag) {
      // Grabbed at the handle's middle, or with Space at the corner's
      // middle; moved by as much as the square must move to the place. The
      // start is measured when the drag begins, not when its line is read,
      // and the end again at each move and at the release: the free area can
      // change in between (a hint fading frees the message band's row and
      // moves a corner placed at the bottom, 0.82.0-rc2 on Windows) and
      // during the drag, which then ended a band's row above the bottom
      // (mitcad#7184).
      struct CubeDrag {
        QPoint from;
        QRect square;
        int steps = 8;
        int pressedLine = 0;
      };
      const auto points = std::make_shared<CubeDrag>();
      const auto end = [this, points, wanted] {
        auto* main = qobject_cast<MainWindow*>(m_main.data());
        if (main == nullptr) {
          return points->from;
        }
        const QRect target = cubeSquareAt(wanted, main->viewer().cubeRoom(), points->square.width());
        return points->from + (target.topLeft() - points->square.topLeft());
      };
      // A place logged while the corner is held is one it only passes, which
      // the script's next click would take (mitcad#7184).
      const auto expectNoPlaces = [this, points, line] {
        static const QRegularExpression places(QStringLiteral("^Orientation cube places:$"));
        if (findLine(places, points->pressedLine) >= 0) {
          fail(line, QStringLiteral("the orientation cube's places were logged while it was dragged"));
        }
      };
      const bool space = option == QLatin1String("space");
      const KeyPress spaceKey{Qt::Key_Space, Qt::NoModifier, QStringLiteral(" ")};
      queue([this, points, space] {
        auto* main = qobject_cast<MainWindow*>(m_main.data());
        QWidget* shownTop = topWindow();
        if (main == nullptr || shownTop == nullptr) {
          return;
        }
        OcctViewer& view = main->viewer();
        const QRect square = view.overlayCubeArea();
        const QPoint grab = space ? square.center() : view.cubeHandle()->geometry().center();
        points->square = square;
        points->from = shownTop->mapFromGlobal(view.mapToGlobal(grab));
        sendMouse(QEvent::MouseMove, points->from, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
      });
      queue([] {}); // the handle shows for the pointer over the corner
      if (space) {
        queue([this, spaceKey] { sendKeyHalf(spaceKey, true); });
      }
      queue([this, points] {
        sendMouse(QEvent::MouseButtonPress, points->from, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
        points->pressedLine = lineCount();
      });
      for (int i = 1; i <= points->steps; ++i) {
        queue([this, points, end, i] {
          const QPoint at = points->from + (end() - points->from) * i / points->steps;
          sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
        });
      }
      if (cancel) {
        const KeyPress escape{Qt::Key_Escape, Qt::NoModifier, QString()};
        queue([this, escape, expectNoPlaces] {
          expectNoPlaces();
          sendKeyHalf(escape, true);
        });
        queue([this, escape] { sendKeyHalf(escape, false); });
      }
      queue([this, end, expectNoPlaces, cancel] {
        if (!cancel) {
          expectNoPlaces();
        }
        sendMouse(QEvent::MouseButtonRelease, end(), Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
      });
      if (space) {
        queue([this, spaceKey] { sendKeyHalf(spaceKey, false); });
      }
      return;
    }
    const bool clamped = option == QLatin1String("clamped");
    const bool movedOff = option == QLatin1String("moved-off");
    const bool keptClear = option == QLatin1String("kept-clear");
    const QString text = a.mid(0, 3).join(QLatin1Char(' '));
    whenReady(
        [this, wanted, clamped, movedOff, keptClear] {
          auto* main = qobject_cast<MainWindow*>(m_main.data());
          if (main == nullptr) {
            m_waitDetail = QStringLiteral("no main window");
            return false;
          }
          OcctViewer& view = main->viewer();
          const QRect square = view.overlayCubeArea();
          const CubePlacement& shown = view.cubePlacement();
          const bool placed = view.cubePlace() == wanted && savedCubePlace() == wanted && !view.cubeMoving();
          bool where = !shown.noRoom;
          if (clamped) {
            where = where && shown.clamped;
          } else if (movedOff) {
            where = where && !shown.movedOff.isEmpty();
          } else if (keptClear) {
            // At its place, or moved off a card that a design's content
            // sizes (the Browser column): under no card either way (below).
            where = where && !shown.clamped;
          } else {
            where = where && !shown.clamped && shown.movedOff.isEmpty() &&
                    (wanted.isDefault() || square == cubeSquareAt(wanted, view.cubeRoom(), square.width()));
          }
          // The Home button goes with the corner; a moved corner is under
          // no card and covers none.
          QWidget* home = namedWidget(&view, QStringLiteral("viewHome"));
          const bool homeInside = home == nullptr || home->isHidden() || square.contains(home->geometry());
          QString under;
          if (!wanted.isDefault()) {
            for (const QRect& card : view.coveredRects()) {
              if (card.intersects(square)) {
                under = QStringLiteral(", under a card at %1,%2 %3x%4")
                            .arg(card.x())
                            .arg(card.y())
                            .arg(card.width())
                            .arg(card.height());
                break;
              }
            }
          }
          const CubePlace saved = savedCubePlace();
          m_waitDetail = QStringLiteral("place %1, saved %2, shown %3,%4 %5x%6 in %7,%8 %9x%10%11%12%13%14%15")
                             .arg(cubePlaceText(view.cubePlace()), cubePlaceText(saved))
                             .arg(square.x())
                             .arg(square.y())
                             .arg(square.width())
                             .arg(square.height())
                             .arg(view.cubeRoom().x())
                             .arg(view.cubeRoom().y())
                             .arg(view.cubeRoom().width())
                             .arg(view.cubeRoom().height())
                             .arg(shown.clamped ? QStringLiteral(", clamped") : QString())
                             .arg(shown.movedOff.isEmpty() ? QString() : QStringLiteral(", moved off ") + shown.movedOff)
                             .arg(shown.noRoom ? QStringLiteral(", no room") : QString())
                             .arg(homeInside ? QString() : QStringLiteral(", the Home button outside it"))
                             .arg(under);
          return placed && where && homeInside && under.isEmpty();
        },
        6, QStringLiteral("the orientation cube is not at %1").arg(text),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: cube place: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-widgets-in-order")) {
    // Each named widget shown, its top below the top of the one before it
    // in the window (mitcad#3729), as the layout settles.
    const QStringList names = a;
    whenReady(
        [this, names] {
          QStringList tops;
          bool ordered = true;
          int previous = std::numeric_limits<int>::min();
          for (const QString& widgetName : names) {
            auto* widget = qobject_cast<QWidget*>(namedWidget(targetWindow(), widgetName));
            if (widget == nullptr || !widget->isVisible()) {
              m_waitDetail = QStringLiteral("%1 is not shown").arg(widgetName);
              return false;
            }
            const int top = widget->mapToGlobal(QPoint()).y();
            tops << QStringLiteral("%1 at %2").arg(widgetName).arg(top);
            ordered = ordered && top > previous;
            previous = top;
          }
          m_waitDetail = tops.join(QStringLiteral(", "));
          return ordered;
        },
        5, QStringLiteral("the widgets are not shown one below another in the order %1").arg(names.join(QStringLiteral(", "))),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: widgets in order: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-text-selection")) {
    // A named text field's whole text and its selected part, exactly
    // (mitcad#4641: kept through a design switch): a line edit, or a text
    // box of several lines (its lines joined by \n), as the field has them
    // with or without the keyboard.
    const QString widgetName = a.at(0);
    const QString text = a.at(1);
    const QString selected = a.at(2);
    whenReady(
        [this, widgetName, text, selected] {
          QWidget* field = namedWidget(targetWindow(), widgetName);
          QString shown;
          QString part;
          if (auto* edit = qobject_cast<QLineEdit*>(field)) {
            shown = edit->text();
            part = edit->selectedText();
          } else if (auto* lines = qobject_cast<QPlainTextEdit*>(field)) {
            shown = lines->toPlainText();
            part = lines->textCursor().selectedText();
            part.replace(QChar::ParagraphSeparator, QLatin1Char('\n'));
          } else if (auto* rich = qobject_cast<QTextEdit*>(field)) {
            // The in-place editor of drafting texts (mitcad#6765).
            shown = rich->toPlainText();
            part = rich->textCursor().selectedText();
            part.replace(QChar::ParagraphSeparator, QLatin1Char('\n'));
          } else {
            m_waitDetail = QStringLiteral("no single text field %1").arg(widgetName);
            return false;
          }
          m_waitDetail = QStringLiteral("text '%1', selected '%2'").arg(shown, part);
          return shown == text && part == selected;
        },
        5, QStringLiteral("field %1 does not have the text '%2' with '%3' selected").arg(widgetName, text, selected));
  } else if (name == QLatin1String("expect-focus-widget")) {
    // The widget with the keyboard, by its name (mitcad#4641: back in the
    // field after a canceled design switch).
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName] {
          const QWidget* focus = QApplication::focusWidget();
          m_waitDetail = focus != nullptr ? QStringLiteral("%1 '%2'")
                                                .arg(QString::fromLatin1(focus->metaObject()->className()), focus->objectName())
                                          : QStringLiteral("none");
          return focus != nullptr && focus->objectName() == widgetName;
        },
        5, QStringLiteral("the keyboard is not in %1").arg(widgetName));
  } else if (name == QLatin1String("expect-widgets-level")) {
    // Two named widgets shown level in the window (mitcad#5437, GitHub
    // mitcad/Mitcad#1735), within a pixel, as the layout settles: `top`,
    // their tops (a list of picks and its ✕); `first-line`, the first's
    // middle and the middle of the second's first line of text, from the
    // top of its text in its font (a check box and its wrapped text; a
    // field and its label, whose text a form's row centers in the label's
    // height, mitcad#6089).
    const QString firstName = a.at(0);
    const QString secondName = a.at(1);
    const QString mode = a.at(2);
    if (mode != QLatin1String("top") && mode != QLatin1String("first-line")) {
      fail(line, QStringLiteral("expect-widgets-level takes top or first-line, not '%1'").arg(mode));
      return;
    }
    whenReady(
        [this, firstName, secondName, mode] {
          auto* first = qobject_cast<QWidget*>(namedWidget(targetWindow(), firstName));
          auto* second = qobject_cast<QWidget*>(namedWidget(targetWindow(), secondName));
          if (first == nullptr || second == nullptr || !first->isVisible() || !second->isVisible()) {
            m_waitDetail = QStringLiteral("%1 and %2 are not both shown").arg(firstName, secondName);
            return false;
          }
          const int firstTop = first->mapToGlobal(QPoint()).y();
          const int secondTop = second->mapToGlobal(QPoint()).y();
          int at = firstTop;
          int wanted = secondTop;
          if (mode == QLatin1String("first-line")) {
            at = firstTop + first->height() / 2;
            const QRect contents = second->contentsRect();
            const int line = second->fontMetrics().height();
            int above = 0; // the room over a label's text
            if (const auto* label = qobject_cast<QLabel*>(second); label != nullptr) {
              const int text = (label->hasHeightForWidth() ? label->heightForWidth(label->width())
                                                           : label->sizeHint().height()) -
                               (label->height() - contents.height());
              const int spare = std::max(0, contents.height() - text);
              above = label->alignment().testFlag(Qt::AlignVCenter)  ? spare / 2
                      : label->alignment().testFlag(Qt::AlignBottom) ? spare
                                                                     : 0;
            }
            wanted = secondTop + contents.top() + above + line / 2;
          }
          m_waitDetail = QStringLiteral("%1 at %2 (%3 high), %4 at %5 (%6 high): %7 against %8")
                             .arg(firstName)
                             .arg(firstTop)
                             .arg(first->height())
                             .arg(secondName)
                             .arg(secondTop)
                             .arg(second->height())
                             .arg(at)
                             .arg(wanted);
          return std::abs(at - wanted) <= 1;
        },
        5, QStringLiteral("%1 and %2 are not level (%3)").arg(firstName, secondName, mode),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: widgets level: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-widgets-edges")) {
    // Named widgets shown in one column of the window (mitcad#5567: a tool
    // card's own fields and its options form's controls), within a pixel,
    // as the layout settles: `left`, their left edges at one x; `right`,
    // their right edges; `both`, both.
    const QString mode = a.at(0);
    if (mode != QLatin1String("left") && mode != QLatin1String("right") && mode != QLatin1String("both")) {
      fail(line, QStringLiteral("expect-widgets-edges takes left, right or both, not '%1'").arg(mode));
      return;
    }
    const QStringList names = a.mid(1);
    if (names.size() < 2) {
      fail(line, QStringLiteral("expect-widgets-edges <left|right|both> <widget> <widget>..."));
      return;
    }
    whenReady(
        [this, names, mode] {
          QStringList seen;
          int leftMost = std::numeric_limits<int>::max();
          int leftLeast = std::numeric_limits<int>::min();
          int rightMost = std::numeric_limits<int>::max();
          int rightLeast = std::numeric_limits<int>::min();
          for (const QString& widgetName : names) {
            auto* widget = qobject_cast<QWidget*>(namedWidget(targetWindow(), widgetName));
            if (widget == nullptr || !widget->isVisible()) {
              m_waitDetail = QStringLiteral("%1 is not shown").arg(widgetName);
              return false;
            }
            const int left = widget->mapToGlobal(QPoint()).x();
            const int right = left + widget->width();
            leftMost = std::min(leftMost, left);
            leftLeast = std::max(leftLeast, left);
            rightMost = std::min(rightMost, right);
            rightLeast = std::max(rightLeast, right);
            seen << QStringLiteral("%1 from %2 to %3").arg(widgetName).arg(left).arg(right);
          }
          m_waitDetail = seen.join(QStringLiteral(", "));
          const bool lefts = leftLeast - leftMost <= 1;
          const bool rights = rightLeast - rightMost <= 1;
          if (mode == QLatin1String("left")) {
            return lefts;
          }
          return mode == QLatin1String("right") ? rights : lefts && rights;
        },
        5, QStringLiteral("%1 do not share their %2 edges").arg(names.join(QStringLiteral(", ")), mode),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: widgets edges: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-accent-highlight")) {
    // The accent whatever the platform's highlight is (mitcad#5565): the
    // application's palette and the palettes a menu, a text field, a text
    // box and a list get (Qt's GTK theme gives them palettes of their own),
    // and a menu's highlighted row as the accent's band.
    whenReady(
        [this] {
          ProbeMenu menu;
          menu.addAction(QStringLiteral("Sketch"));
          QAction* row = menu.addAction(QStringLiteral("Extrude"));
          QStringList palettes;
          QString problem;
#ifndef Q_OS_MACOS
          const QLineEdit field;
          const QPlainTextEdit box;
          const QListWidget list;
          const std::pair<QString, QPalette> shown[] = {{QStringLiteral("application"), QApplication::palette()},
                                                        {QStringLiteral("menu"), menu.palette()},
                                                        {QStringLiteral("text field"), field.palette()},
                                                        {QStringLiteral("text box"), box.palette()},
                                                        {QStringLiteral("list"), list.palette()}};
          for (const auto& [where, palette] : shown) {
            palettes << QStringLiteral("%1 %2").arg(where, palette.color(QPalette::Highlight).name());
            const QString wrong = accentHighlightProblem(palette);
            if (problem.isEmpty() && !wrong.isEmpty()) {
              problem = QStringLiteral("the %1's palette: %2").arg(where, wrong);
            }
          }
#endif
          QString seen;
          const QString band = menuRowBandProblem(menu, row, seen);
          if (problem.isEmpty()) {
            problem = band;
          }
          m_waitDetail = QStringLiteral("%1; menu %2%3")
                             .arg(palettes.isEmpty() ? QStringLiteral("palettes the system's (macOS)")
                                                     : palettes.join(QStringLiteral(", ")),
                                  seen, problem.isEmpty() ? QString() : QStringLiteral("; ") + problem);
          return problem.isEmpty();
        },
        5, QStringLiteral("the palettes or a menu's highlighted row are not in the accent"),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: accent highlight: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("capture-widget-property")) {
    // capture-widget-property <variable> <object-name> <property>
    // (mitcad#5596): the named widget's property in the window the steps
    // are aimed at, as expect-widget-property compares it.
    QWidget* window = targetWindow();
    QObject* widget = window != nullptr && window->objectName() == a.at(1) ? window : namedWidget(window, a.at(1));
    const QVariant value = widget ? widget->property(a.at(2).toUtf8().constData()) : QVariant();
    if (!value.isValid()) {
      fail(line, QStringLiteral("widget %1 has no property %2 to capture").arg(a.at(1), a.at(2)));
      return;
    }
    const QString text = widgetPropertyText(value);
    m_vars.insert(a.at(0), text);
    qDebug().noquote() << QStringLiteral("TestDriver: captured %1 = %2 (%3.%4)").arg(a.at(0), text, a.at(1), a.at(2));
  } else if (name == QLatin1String("expect-no-widget")) {
    // expect-no-widget <object-name> (mitcad#5596): no widget by that name
    // shown in the window the steps are aimed at, such as a panel's rows
    // that are left out until another row is set.
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName] {
          QWidget* window = targetWindow();
          if (window == nullptr) {
            m_waitDetail = QStringLiteral("no window");
            return false;
          }
          int shown = 0;
          for (const QWidget* candidate : window->findChildren<QWidget*>(widgetName)) {
            if (candidate->isVisible()) {
              ++shown;
            }
          }
          m_waitDetail = QStringLiteral("%1 shown: %2").arg(widgetName).arg(shown);
          return shown == 0;
        },
        5, QStringLiteral("%1 is shown").arg(widgetName),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: no widget: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-texts-without")) {
    // expect-texts-without <object-name> <regex> (mitcad#7164): the texts,
    // the tooltips and the drop-downs' choices of a shown widget and of every
    // widget in it, also of the rows hidden now, have no match.
    QRegularExpression re;
    if (!regex(a.at(1), re)) return;
    QWidget* root = namedWidget(targetWindow(), a.at(0));
    if (root == nullptr || !root->isVisible()) {
      fail(line, QStringLiteral("no widget %1 is shown").arg(a.at(0)));
      return;
    }
    QList<QWidget*> widgets = root->findChildren<QWidget*>();
    widgets.prepend(root);
    int read = 0;
    for (const QWidget* widget : std::as_const(widgets)) {
      QStringList texts{widget->toolTip()};
      for (const char* property : {"text", "title", "placeholderText"}) {
        texts << widget->property(property).toString();
      }
      if (const auto* choices = qobject_cast<const QComboBox*>(widget)) {
        for (int i = 0; i < choices->count(); ++i) {
          texts << choices->itemText(i) << choices->itemData(i, Qt::ToolTipRole).toString();
        }
      }
      for (const QString& text : std::as_const(texts)) {
        read += text.isEmpty() ? 0 : 1;
        if (re.match(text).hasMatch()) {
          fail(line, QStringLiteral("%1 says '%2'").arg(widget->objectName(), text));
          return;
        }
      }
    }
    if (read == 0) {
      fail(line, QStringLiteral("%1 has no text").arg(a.at(0)));
      return;
    }
    qDebug().noquote() << QStringLiteral("TestDriver: %1 texts of %2 without '%3'")
                              .arg(QString::number(read), a.at(0), a.at(1));
  } else if (name == QLatin1String("expect-input-focus")) {
    // The object the system's input method talks to, by its name
    // (mitcad#5556): QGuiApplication::focusObject(), the focus object of
    // the focused window. A popup's field has the keys through Qt's grab
    // without it (expect-focus-widget); the input method follows only this.
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName] {
          const QObject* object = QGuiApplication::focusObject();
          const QWindow* window = QGuiApplication::focusWindow();
          const auto named = [](const QObject* value) {
            return value != nullptr ? QStringLiteral("%1 '%2'")
                                          .arg(QString::fromLatin1(value->metaObject()->className()), value->objectName())
                                    : QStringLiteral("none");
          };
          m_waitDetail = QStringLiteral("focus object %1, focus window %2").arg(named(object), named(window));
          return object != nullptr && object->objectName() == widgetName;
        },
        5, QStringLiteral("the system's input method does not follow %1").arg(widgetName),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: input focus: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-choice-readable")) {
    // A drop-down's shown option readable on its field as its window draws
    // it (mitcad#5716): in the field's text area (the style's edit field,
    // without the frame and the arrow) the most common colour is the
    // field's background and the pixel of the most contrast to it the
    // text. The text at least <ratio>:1 against the background (WCAG), and
    // the theme's text color: within antialiasing of the Text, ButtonText
    // or WindowText the application's palette gives a drop-down, not a
    // colour of its own that stays when the theme changes.
    bool number = false;
    const double wanted = a.at(1).toDouble(&number);
    if (!number || wanted < 1.0) {
      fail(line, QStringLiteral("expect-choice-readable <object-name> <contrast ratio, at least 1>"));
      return;
    }
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName, wanted] {
          QWidget* top = topWindow();
          auto* combo = qobject_cast<QComboBox*>(namedWidget(m_main.data(), widgetName));
          if (top == nullptr || combo == nullptr || !combo->isVisible()) {
            m_waitDetail = QStringLiteral("no visible drop-down %1").arg(widgetName);
            return false;
          }
          QStyleOptionComboBox option;
          option.initFrom(combo);
          option.editable = combo->isEditable();
          option.frame = combo->hasFrame();
          option.currentText = combo->currentText();
          const QRect field =
              combo->style()
                  ->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, combo)
                  .adjusted(1, 1, -1, -1);
          const QRect area =
              QRect(top->mapFromGlobal(combo->mapToGlobal(field.topLeft())), field.size()).intersected(top->rect());
          const QImage shot =
              area.isEmpty() ? QImage() : top->grab(area).toImage().convertToFormat(QImage::Format_RGB32);
          if (shot.isNull()) {
            m_waitDetail = QStringLiteral("%1 has no text area in its window").arg(widgetName);
            return false;
          }
          QHash<QRgb, int> counts;
          QRgb background = 0;
          int most = 0;
          for (int y = 0; y < shot.height(); ++y) {
            for (int x = 0; x < shot.width(); ++x) {
              const QRgb rgb = shot.pixel(x, y);
              if (const int count = ++counts[rgb]; count > most) {
                most = count;
                background = rgb;
              }
            }
          }
          const QColor back(background);
          QColor text = back;
          double contrast = 1.0;
          for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
            const QColor seen(it.key());
            if (const double ratio = contrastRatio(seen, back); ratio > contrast) {
              contrast = ratio;
              text = seen;
            }
          }
          // The theme's colours for a drop-down's text: the class palette
          // the application gives it, not the widget's own.
          const QPalette theme = QApplication::palette(combo);
          int off = std::numeric_limits<int>::max();
          QString role;
          const std::array<std::pair<QPalette::ColorRole, const char*>, 3> roles{
              {{QPalette::Text, "Text"}, {QPalette::ButtonText, "ButtonText"}, {QPalette::WindowText, "WindowText"}}};
          for (const auto& [colorRole, roleName] : roles) {
            const QColor themed = theme.color(QPalette::Active, colorRole);
            if (const int distance = channelDistance(text, themed); distance < off) {
              off = distance;
              role = QStringLiteral("%1 %2").arg(QString::fromLatin1(roleName), themed.name());
            }
          }
          // A text pixel within this of the theme's colour: a glyph's
          // antialiased stem may not cover a whole pixel.
          constexpr int kAntialiasing = 64;
          m_waitDetail = QStringLiteral("%1 '%2': text %3 on %4, %5:1 (at least %6:1), the theme's %7, off by %8")
                             .arg(widgetName, combo->currentText(), text.name(), back.name())
                             .arg(contrast, 0, 'f', 1)
                             .arg(wanted, 0, 'f', 1)
                             .arg(role)
                             .arg(off);
          return contrast >= wanted && off <= kAntialiasing;
        },
        6, QStringLiteral("the shown option of %1 is not readable in the theme's text color").arg(a.at(0)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: choice readable: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("dialog-move")) {
    double x = 0;
    double y = 0;
    QWidget* window = targetWindow();
    if (!window || window == m_main.data() || !m_main || m_main->screen() == nullptr || !toNumber(a.at(0), x) ||
        !toNumber(a.at(1), y) || std::abs(x) > 10000 || std::abs(y) > 10000) {
      fail(line, QStringLiteral("dialog-move requires a focused dialog, a main window and offsets -10000..10000"));
      return;
    }
    const QPoint place = m_main->screen()->availableGeometry().topLeft() + QPoint(qRound(x), qRound(y));
    window->move(place);
    qDebug().noquote() << QStringLiteral("TestDriver: dialog moved to %1,%2").arg(place.x()).arg(place.y());
    m_notBefore = std::max(m_notBefore, m_clock.elapsed() + 300);
  } else if (name == QLatin1String("expect-focus-ring")) {
    // The ring of the widget with the keyboard as its window draws it
    // (mitcad#6317): at the middle of each edge, within 3 px of it, a pixel
    // of the accent. What is behind the ring is read just inside its
    // top-left corner, clear of the ring and of an icon in the middle.
    const QString widgetName = a.at(0);
    whenReady(
        [this, widgetName] {
          const QWidget* widget = namedWidget(m_main.data(), widgetName);
          if (widget == nullptr || !widget->isVisible()) {
            m_waitDetail = QStringLiteral("no visible widget %1").arg(widgetName);
            return false;
          }
          if (!widget->hasFocus()) {
            m_waitDetail = QStringLiteral("%1 does not have the keyboard").arg(widgetName);
            return false;
          }
          QWidget* window = widget->window();
          const QRect area(widget->mapTo(window, QPoint(0, 0)), widget->size());
          const QImage shot = window->grab(area).toImage().convertToFormat(QImage::Format_RGB32);
          if (shot.width() < 12 || shot.height() < 12) {
            m_waitDetail = QStringLiteral("%1 is only %2x%3").arg(widgetName).arg(shot.width()).arg(shot.height());
            return false;
          }
          const QColor accent = accentColor(surfacePalette(widget));
          const int deep = std::max(1, qRound(3.0 * shot.devicePixelRatio()));
          const int inside = std::min({qRound(5.0 * shot.devicePixelRatio()), shot.width() / 2, shot.height() / 2});
          const QColor background = shot.pixelColor(inside, inside);
          const QPoint middle = shot.rect().center();
          // The worst edge's nearest pixel to the accent.
          int off = 0;
          for (int edge = 0; edge < 4; ++edge) {
            int nearest = std::numeric_limits<int>::max();
            for (int i = 0; i < deep; ++i) {
              const QPoint at = edge == 0   ? QPoint(middle.x(), i)
                                : edge == 1 ? QPoint(middle.x(), shot.height() - 1 - i)
                                : edge == 2 ? QPoint(i, middle.y())
                                            : QPoint(shot.width() - 1 - i, middle.y());
              nearest = std::min(nearest, channelDistance(shot.pixelColor(at), accent));
            }
            off = std::max(off, nearest);
          }
          const double contrast = contrastRatio(accent, background);
          m_waitDetail = QStringLiteral("%1: accent %2 on %3, %4:1 (at least 3:1), off by %5 at the worst edge")
                             .arg(widgetName, accent.name(), background.name())
                             .arg(contrast, 0, 'f', 1)
                             .arg(off);
          return off <= 24 && contrast >= 3.0;
        },
        6, QStringLiteral("%1 shows no focus ring").arg(widgetName),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: focus ring: %1").arg(m_waitDetail); });
  }
}

} // namespace mitcad
