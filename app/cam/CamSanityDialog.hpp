// SPDX-License-Identifier: MIT
#pragma once

// Sanity Check's report (mitcad#8011, docs/cam.md "Sanity Check"): the page
// core/model-cam makes (`cam_sanity_check`), shown read-only, with Save… for
// the same page as one file. The page carries its pictures in itself as SVG
// data; the window draws them as wide as it is, at most their own width, and
// everything else of the page wraps, so that it reads at a narrow width and
// with large text. No link is opened and nothing outside the page is read.

#include <functional>
#include <vector>

#include <QByteArray>
#include <QDialog>
#include <QString>

class QTextBrowser;

namespace mitcad {

// The page with the model's own sentences in it (`<span class="said">`)
// shown by `shown`, which is given each as plain text.
QString camSanityPage(const QString& html, const std::function<QString(const QString&)>& shown);

// The page for a QTextBrowser: without its style, so that it has the
// application's font and colours, and each SVG picture's data moved to
// `pictures`, named by its place there ("mitcad-picture:0").
QString camSanityWindowPage(QString html, std::vector<QByteArray>& pictures);

class CamSanityDialog : public QDialog {
  Q_OBJECT

public:
  // `save` runs for Save… with this window as the parent of its dialogs.
  CamSanityDialog(const QString& title, const QString& html, std::function<void(QWidget*)> save,
                  QWidget* parent = nullptr);

  QTextBrowser* browser() const { return m_browser; }

private:
  QTextBrowser* m_browser = nullptr;
};

} // namespace mitcad
