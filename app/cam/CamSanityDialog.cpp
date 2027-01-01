// SPDX-License-Identifier: MIT
#include "CamSanityDialog.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QDialogButtonBox>
#include <QFontMetrics>
#include <QImage>
#include <QPainter>
#include <QPushButton>
#include <QRegularExpression>
#include <QResizeEvent>
#include <QSvgRenderer>
#include <QTextBrowser>
#include <QTextDocument>
#include <QUrl>
#include <QVariant>
#include <QVBoxLayout>

namespace mitcad {
namespace {

const QString& saidStart() {
  static const QString kStart = QStringLiteral("<span class=\"said\">");
  return kStart;
}

const QString& saidEnd() {
  static const QString kEnd = QStringLiteral("</span>");
  return kEnd;
}

// The text of a piece of the page, whose only markup is what the model
// escaped.
QString plainText(QString html) {
  html.replace(QStringLiteral("&lt;"), QStringLiteral("<"));
  html.replace(QStringLiteral("&gt;"), QStringLiteral(">"));
  html.replace(QStringLiteral("&quot;"), QStringLiteral("\""));
  html.replace(QStringLiteral("&amp;"), QStringLiteral("&"));
  return html;
}

QUrl pictureUrl(std::size_t index) { return QUrl(QStringLiteral("mitcad-picture:%1").arg(index)); }

// The report's text with its pictures at the width there is.
class ReportBrowser : public QTextBrowser {
public:
  ReportBrowser(std::vector<QByteArray> pictures, QWidget* parent)
      : QTextBrowser(parent), m_pictures(std::move(pictures)) {
    setLineWrapMode(QTextEdit::FixedPixelWidth);
    setLineWrapColumnOrWidth(textWidth());
  }

  // Only the page's own pictures; anything else named in it is not read.
  QVariant loadResource(int type, const QUrl& name) override {
    if (type == QTextDocument::ImageResource) {
      for (std::size_t i = 0; i < m_pictures.size(); ++i) {
        if (pictureUrl(i) == name) {
          return picture(m_pictures[i]);
        }
      }
    }
    return {};
  }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QTextBrowser::resizeEvent(event);
    setLineWrapColumnOrWidth(textWidth());
    if (m_pictures.empty() || pictureWidth() == m_drawnFor) {
      return;
    }
    m_drawnFor = pictureWidth();
    for (std::size_t i = 0; i < m_pictures.size(); ++i) {
      document()->addResource(QTextDocument::ImageResource, pictureUrl(i), picture(m_pictures[i]));
    }
    document()->markContentsDirty(0, document()->characterCount());
  }

private:
  // Qt rounds the columns of a table to whole pixels, so a table as wide as
  // the text can stand a pixel over it: that has room here, and no
  // horizontal scroll bar comes.
  int textWidth() const { return std::max(1, viewport()->width() - 2); }

  int pictureWidth() const {
    return std::max(80, textWidth() - static_cast<int>(std::ceil(2.0 * document()->documentMargin())));
  }

  QImage picture(const QByteArray& svg) const {
    QSvgRenderer renderer(svg);
    const QSizeF own = renderer.defaultSize();
    if (!renderer.isValid() || own.width() <= 0.0 || own.height() <= 0.0) {
      return {};
    }
    const double scale = std::min(1.0, pictureWidth() / own.width());
    const double ratio = devicePixelRatioF();
    QImage image((own * scale * ratio).toSize().expandedTo(QSize(1, 1)), QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::white);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    renderer.render(&painter);
    painter.end();
    image.setDevicePixelRatio(ratio);
    return image;
  }

  std::vector<QByteArray> m_pictures;
  int m_drawnFor = 0;
};

} // namespace

QString camSanityPage(const QString& html, const std::function<QString(const QString&)>& shown) {
  QString page;
  page.reserve(html.size());
  qsizetype from = 0;
  for (;;) {
    const qsizetype at = html.indexOf(saidStart(), from);
    const qsizetype text = at + saidStart().size();
    const qsizetype end = at < 0 ? -1 : html.indexOf(saidEnd(), text);
    if (end < 0) {
      return page + html.mid(from);
    }
    page += html.mid(from, at - from) + shown(plainText(html.mid(text, end - text))).toHtmlEscaped();
    from = end + saidEnd().size();
  }
}

QString camSanityWindowPage(QString html, std::vector<QByteArray>& pictures) {
  pictures.clear();
  static const QRegularExpression kStyle(QStringLiteral("<style>.*?</style>"),
                                         QRegularExpression::DotMatchesEverythingOption);
  html.remove(kStyle);
  const QString start = QStringLiteral("src=\"data:image/svg+xml;base64,");
  QString page;
  qsizetype from = 0;
  for (;;) {
    const qsizetype at = html.indexOf(start, from);
    const qsizetype data = at + start.size();
    const qsizetype end = at < 0 ? -1 : html.indexOf(QLatin1Char('"'), data);
    if (end < 0) {
      return page + html.mid(from);
    }
    page += html.mid(from, at - from) + QStringLiteral("src=\"%1\"").arg(pictureUrl(pictures.size()).toString());
    pictures.push_back(QByteArray::fromBase64(html.mid(data, end - data).toLatin1()));
    from = end + 1;
  }
}

CamSanityDialog::CamSanityDialog(const QString& title, const QString& html, std::function<void(QWidget*)> save,
                                 QWidget* parent)
    : QDialog(parent) {
  setObjectName(QStringLiteral("camSanityDialog"));
  setWindowTitle(title);
  auto* layout = new QVBoxLayout(this);
  std::vector<QByteArray> pictures;
  const QString page = camSanityWindowPage(html, pictures);
  m_browser = new ReportBrowser(std::move(pictures), this);
  m_browser->setObjectName(QStringLiteral("camSanityReport"));
  m_browser->setAccessibleName(title);
  m_browser->setOpenLinks(false);
  m_browser->setReadOnly(true);
  // Always there: one that came and went with the pictures' height would
  // change the width they are drawn for.
  m_browser->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOn);
  m_browser->setHtml(page);
  layout->addWidget(m_browser, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close, this);
  QPushButton* saveButton = buttons->addButton(tr("Save…"), QDialogButtonBox::ActionRole);
  saveButton->setObjectName(QStringLiteral("camSanitySave"));
  saveButton->setToolTip(tr("Saves the report with its pictures as one web page"));
  saveButton->setAutoDefault(false);
  connect(saveButton, &QPushButton::clicked, this, [this, save = std::move(save)] {
    if (save) {
      save(this);
    }
  });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  const QFontMetrics metrics = fontMetrics();
  resize(metrics.averageCharWidth() * 110, metrics.lineSpacing() * 40);
}

} // namespace mitcad
