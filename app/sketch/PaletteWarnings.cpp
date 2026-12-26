// SPDX-License-Identifier: MIT
#include "PaletteWarnings.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QAction>
#include <QBuffer>
#include <QByteArray>
#include <QContextMenuEvent>
#include <QCursor>
#include <QDebug>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QMenu>
#include <QMouseEvent>
#include <QPalette>
#include <QPixmap>
#include <QPoint>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/FeatureStatus.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "PaletteTexts.hpp"

namespace mitcad::sketch {
namespace {

// A warning's text; with `clicked` set it reacts to clicks anywhere on it,
// whatever line of the wrapped text the pointer is over. With `menu` set
// a right-click (or the Menu key) opens its menu (mitcad#3956).
class WarningLabel : public QLabel {
public:
  std::function<void()> clicked;
  std::function<void(const QPoint&)> menu;

protected:
  void mousePressEvent(QMouseEvent* event) override {
    if (clicked && event->button() == Qt::LeftButton) {
      event->accept();
      return;
    }
    QLabel::mousePressEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (clicked && event->button() == Qt::LeftButton) {
      event->accept();
      if (rect().contains(event->position().toPoint())) {
        clicked();
      }
      return;
    }
    QLabel::mouseReleaseEvent(event);
  }

  void contextMenuEvent(QContextMenuEvent* event) override {
    if (menu) {
      event->accept();
      menu(event->globalPos());
      return;
    }
    QLabel::contextMenuEvent(event);
  }
};

// The existing action's words (mitcad#1935: the Timeline's and the
// Browser's context menus), translated once for every place.
QString acknowledgeText() {
  return QCoreApplication::translate("mitcad::BrowserController", "Acknowledge Warning");
}

QString showAgainText() {
  return QCoreApplication::translate("mitcad::BrowserController", "Show Warning Again");
}

// The warning's icon grayed, as rich text: an acknowledged warning's
// quiet look (mitcad#3956), as the warnings badge's menu dims its icon.
QString quietWarningIconHtml(int size = 14) {
  const QPixmap pixmap = noticeIcon(NoticeLevel::Warning).pixmap(QSize(2 * size, 2 * size), QIcon::Disabled);
  QByteArray png;
  QBuffer buffer(&png);
  if (!buffer.open(QIODevice::WriteOnly) || !pixmap.save(&buffer, "PNG")) {
    return QString();
  }
  return QStringLiteral("<img src=\"data:image/png;base64,%1\" width=\"%2\" height=\"%2\" "
                        "style=\"vertical-align: middle\">")
      .arg(QString::fromLatin1(png.toBase64()))
      .arg(size);
}

} // namespace

PaletteWarnings::PaletteWarnings(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("paletteWarnings"));
  m_layout = new QVBoxLayout(this);
  m_layout->setContentsMargins(0, 0, 0, 0);
  m_layout->setSpacing(2);
  // Acknowledge Warning under the feature's warnings (mitcad#3956): the
  // compact button of the palette's other actions under a warning (Project
  // Again), reached with Tab; a click does not take the keyboard.
  m_acknowledgeRow = new QWidget(this);
  auto* row = new QHBoxLayout(m_acknowledgeRow);
  row->setContentsMargins(0, 2, 0, 2);
  if (chromeStyle() == ChromeStyle::Floating) {
    m_acknowledgeButton = new CapsuleButton(acknowledgeText());
  } else {
    m_acknowledgeButton = new QPushButton(acknowledgeText());
  }
  m_acknowledgeButton->setObjectName(QStringLiteral("paletteAcknowledgeWarning"));
  m_acknowledgeButton->setFocusPolicy(Qt::TabFocus);
  row->addWidget(m_acknowledgeButton);
  row->addStretch(1);
  connect(m_acknowledgeButton, &QAbstractButton::clicked, this, [this] {
    if (acknowledge) {
      qDebug().noquote() << QStringLiteral("Palette: %1 from the button")
                                .arg(m_acknowledged ? QStringLiteral("Show Warning Again")
                                                    : QStringLiteral("Acknowledge Warning"));
      acknowledge(!m_acknowledged);
    }
  });
  m_acknowledgeRow->hide();
  m_layout->addWidget(m_acknowledgeRow);
  hide();
}

void PaletteWarnings::setWarnings(const QStringList& warnings, const std::vector<QStringList>& entities, int own,
                                  bool acknowledged) {
  std::vector<QStringList> about = entities;
  about.resize(static_cast<std::size_t>(warnings.size()));
  own = std::clamp(own, 0, static_cast<int>(warnings.size()));
  acknowledged = acknowledged && own > 0;
  if (warnings == m_shown && about == m_entities && own == m_own && acknowledged == m_acknowledged) {
    return;
  }
  m_shown = warnings;
  m_entities = about;
  m_own = own;
  m_acknowledged = acknowledged;
  for (QLabel* label : m_labels) {
    label->hide();
    label->deleteLater();
  }
  m_labels.clear();
  m_linked.clear();
  m_layout->removeWidget(m_acknowledgeRow);
  const QString color = warningColor(palette()).name();
  // An acknowledged warning's quiet look: the secondary text, the icon
  // grayed and the words that say so, as the Timeline's tooltip has them.
  const QString quiet = noticeColor(NoticeLevel::Information, palette()).name();
  bool anyLinked = false;
  for (int i = 0; i < warnings.size(); ++i) {
    auto* label = new WarningLabel;
    label->setObjectName(QStringLiteral("paletteWarning%1").arg(i));
    label->setWordWrap(true);
    label->setTextFormat(Qt::RichText);
    const bool feature = i < m_own;
    const bool seen = feature && m_acknowledged;
    const QString icon = seen ? quietWarningIconHtml() : noticeIconHtml(NoticeLevel::Warning);
    // In the interface language (mitcad#5922); m_shown, compared above and
    // logged, keeps the model's English.
    const QString text = paletteWarningText(warnings[i], seen,
                                            [](const QString& english) { return mitcad::modelMessage(english); });
    const bool linked = !m_entities[static_cast<std::size_t>(i)].isEmpty();
    if (linked) {
      // A link: underlined, a pointing hand; a click selects the curves
      // and points the warning is about.
      label->setText(icon + QStringLiteral("&nbsp;<span style='color:%1; text-decoration: underline;'>%2</span>")
                                .arg(seen ? quiet : color, text.toHtmlEscaped()));
      label->setCursor(Qt::PointingHandCursor);
      label->setToolTip(tr("Click to select the curves this is about"));
      label->clicked = [this, i] {
        if (activated) {
          activated(i);
        }
      };
      anyLinked = true;
    } else {
      // The warning's icon as well as its colour (mitcad#1040).
      label->setText(icon + QStringLiteral("&nbsp;<span style='color:%1'>%2</span>")
                                .arg(seen ? quiet : color, text.toHtmlEscaped()));
    }
    if (feature) {
      // The feature's warning: Acknowledge Warning or Show Warning Again
      // on a right-click (mitcad#3956).
      label->menu = [this](const QPoint& global) { showMenu(global); };
    }
    m_layout->addWidget(label);
    m_labels.push_back(label);
    m_linked.push_back(linked);
    if (i + 1 == m_own) {
      m_layout->addWidget(m_acknowledgeRow);
    }
  }
  if (m_own == 0) {
    m_layout->addWidget(m_acknowledgeRow);
  }
  // The button covers the feature's warnings together, and says so.
  m_acknowledgeButton->setText(m_acknowledged ? showAgainText() : acknowledgeText());
  m_acknowledgeButton->setIcon(themeIcon(m_acknowledged ? QStringLiteral("warning") : QStringLiteral("ok")));
  m_acknowledgeButton->setToolTip(
      m_acknowledged ? tr("Shows this sketch's %n warning(s) as a warning again", nullptr, m_own)
                     : tr("Marks this sketch's %n warning(s) as seen until they change", nullptr, m_own));
  m_acknowledgeRow->setVisible(m_own > 0);
  setVisible(!warnings.isEmpty());
  if (anyLinked || m_own > 0) {
    // Once laid out.
    TestSync::singleShot(50, this, [this] { logLayout(); });
  }
}

void PaletteWarnings::showMenu(const QPoint& global) {
  if (m_own == 0) {
    return;
  }
  QMenu menu(this);
  const bool again = m_acknowledged;
  QAction* action =
      menu.addAction(themeIcon(again ? QStringLiteral("warning") : QStringLiteral("ok")), again ? showAgainText()
                                                                                                : acknowledgeText());
  connect(action, &QAction::triggered, this, [this, again] {
    if (acknowledge) {
      qDebug().noquote() << QStringLiteral("Palette: %1 from the warning's menu")
                                .arg(again ? QStringLiteral("Show Warning Again") : QStringLiteral("Acknowledge Warning"));
      acknowledge(!again);
    }
  });
  // "Palette warning menu: Acknowledge Warning", for UI tests.
  qDebug().noquote() << QStringLiteral("Palette warning menu: %1")
                            .arg(again ? QStringLiteral("Show Warning Again") : QStringLiteral("Acknowledge Warning"));
  // The shared presenter: it closes with its design (mitcad#3341).
  execMenu(&menu, global);
}

void PaletteWarnings::logLayout() const {
  if (!uiPlacesLogged()) {
    return;
  }
  for (std::size_t i = 0; i < m_labels.size(); ++i) {
    const QLabel* label = m_labels[i];
    if (!label->isVisible()) {
      continue;
    }
    const QPoint center = GlassCard::mapToHost(label, label->rect().center());
    if (static_cast<int>(i) < m_own) {
      // "Palette feature warning 0 at x,y: acknowledged", for UI tests
      // (mitcad#3956).
      qDebug().noquote() << QStringLiteral("Palette feature warning %1 at %2,%3: %4")
                                .arg(i)
                                .arg(center.x())
                                .arg(center.y())
                                .arg(m_acknowledged ? QStringLiteral("acknowledged") : QStringLiteral("active"));
    }
    if (!m_linked[i]) {
      continue;
    }
    // "Palette warning 0 at x,y: a link (pointing hand), tooltip "Click to
    // select ..."", for UI tests: the place and the label's own look.
    const bool hand = label->cursor().shape() == Qt::PointingHandCursor;
    const bool underlined = label->text().contains(QStringLiteral("text-decoration: underline"));
    qDebug().noquote() << QStringLiteral("Palette warning %1 at %2,%3: %4 (%5), tooltip \"%6\"")
                              .arg(i)
                              .arg(center.x())
                              .arg(center.y())
                              .arg(underlined ? QStringLiteral("a link") : QStringLiteral("plain text"),
                                   hand ? QStringLiteral("pointing hand") : QStringLiteral("arrow"),
                                   label->toolTip());
  }
  if (m_acknowledgeRow->isVisible()) {
    // "Palette paletteAcknowledgeWarning at x,y: Acknowledge Warning".
    const QPoint center = GlassCard::mapToHost(m_acknowledgeButton, m_acknowledgeButton->rect().center());
    qDebug().noquote() << QStringLiteral("Palette paletteAcknowledgeWarning at %1,%2: %3")
                              .arg(center.x())
                              .arg(center.y())
                              .arg(m_acknowledged ? QStringLiteral("Show Warning Again")
                                                  : QStringLiteral("Acknowledge Warning"));
  }
}

} // namespace mitcad::sketch
