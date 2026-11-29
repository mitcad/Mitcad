// SPDX-License-Identifier: MIT
#pragma once

// A CEF browser shown in a Qt widget (mitcad#1579): windowless (off-screen)
// rendering, CefRenderHandler::OnPaint's software buffer painted into the
// widget (never a GPU texture: composited in software, with or without a
// GPU; WebGL is drawn on the GPU where there is one, mitcad#1861; each page
// loaded is asked how it draws WebGL and its console's errors are kept for
// the feedback diagnostics, mitcad#1906), and the
// widget's mouse, wheel, keys, input method, clipboard and cursor forwarded
// to it. No native child window, so it needs no native embedding on any
// platform (Wayland, macOS). Downloads go where the owner says
// (beforeDownload), with their progress (downloadUpdated).
//
// Sharp at any display scale (mitcad#1657): CEF paints windowless frames at
// a scale of 1 whatever GetScreenInfo says (156.0.27 and .28, at 1.65 and 2),
// so the view is given to CEF in physical pixels at a scale of 1, and the
// page's zoom is the display's scale: the page is laid out at the view's
// size in CSS pixels and painted into every physical pixel. Mouse, wheel,
// clickAt, the input method's and the popup's rectangles are converted
// between the view's (logical) and CEF's (physical) coordinates.
//
// Each frame at the scale it was painted with (mitcad#1716): every size the
// view gives CEF is kept with the scale it was given at, and a frame is
// drawn at the scale of the request its size came from, from the view's top
// left. During a live resize CEF still delivers frames of the earlier size:
// they keep their own scale (not stretched to the view), so a resize never
// alternates between two scales. CEF is told the screen changed only when
// the screen or its scale does, not on every resize.

#include <cstdint>
#include <deque>
#include <functional>
#include <map>
#include <memory>

#include <QImage>
#include <QPointer>
#include <QRect>
#include <QSize>
#include <QString>
#include <QUrl>
#include <QVariant>
#include <QWidget>

#include "include/cef_browser.h"
#include "include/wrapper/cef_message_router.h"
#include "webbrowser/ComponentWebFiles.hpp"

class QEvent;
class QFocusEvent;
class QHideEvent;
class QInputMethodEvent;
class QKeyEvent;
class QMouseEvent;
class QPaintEvent;
class QResizeEvent;
class QShowEvent;
class QWheelEvent;
class QWindow;

namespace mitcad {

namespace cef {
class BrowserClient;
class BridgeHandler;
}

class CefView : public QWidget {
  Q_OBJECT

public:
  // A download's state for downloadUpdated.
  using DownloadState = WebDownloadState;

  explicit CefView(QWidget* parent = nullptr);
  // A tutorial's page (mitcad#2012, CefBridgeConfig.hpp): window.mitcad is
  // given to the pages of `bridgeFolder` (an installed tutorial package's
  // local files) and to no other page; its calls go to bridgeCall, and
  // sendBridgeEvent reaches its listeners.
  CefView(QWidget* parent, const QString& bridgeFolder);
  ~CefView() override;

  // A call of window.mitcad ({"call", "args"}): the answer's JSON, or false
  // with the reason. Run from the event loop.
  std::function<bool(const QString& request, QString* answer, QString* error)> bridgeCall;
  void sendBridgeEvent(const QString& json);

  void load(const QUrl& url);
  // A page of its own (a data: address).
  void setHtml(const QString& html);
  void back();
  void forward();
  void reload();
  bool canGoBack() const { return m_canGoBack; }
  bool canGoForward() const { return m_canGoForward; }
  QUrl url() const { return m_url; }
  QString title() const { return m_title; }
  // Runs a script in the page; what it tells MitCad comes back as
  // consoleMessage() of the lines it logs that start with "mitcad:".
  void runJavaScript(const QString& script);
  // A left click at a point of the view, as real input (the tests'): a
  // point of the page in its CSS pixels, which are the view's own at any
  // display scale (the page's zoom is the scale).
  void clickAt(const QPoint& point);
  // Cookies and site sign-ins, HTTP authentication, the cache.
  void clearBrowsingData();
  // Before CEF ends (CefEngine), and as the view goes: the tutorials' bridge
  // and the browser closed and let go. A view that outlives CEF (a tutorial
  // pane destroyed with its window after CEF's shutdown) has nothing of
  // CEF's left to release then (mitcad#2394).
  void closeBrowser();
  // The GPU path failed this run (CefEngine, mitcad#1906): gpuFailed().
  void gpuFailedNotice() { emit gpuFailed(); }
  // The page found WebGL off in a run without software WebGL (CefEngine,
  // mitcad#2679): softwareWebglMissing().
  void softwareWebglMissingNotice() { emit softwareWebglMissing(); }

  // Where a download goes: its full path, or empty to refuse it. Called
  // with the file's suggested name and the address.
  std::function<QString(const QString& suggestedName, const QUrl& url)> beforeDownload;

signals:
  void urlChanged(const QUrl& url);
  void titleChanged(const QString& title);
  void loadFinished(bool ok);
  void navigationChanged();
  // A line of the page's console that starts with "mitcad:"; `fromMitCad`
  // when MitCad's own script (runJavaScript) logged it, not the page
  // (mitcad#2615: only those make MitCad act).
  void consoleMessage(const QString& message, bool fromMitCad);
  // A tutorial's page (mitcad#2615): the user clicked a link to the web,
  // which the page does not follow; the owner may open it in the system's
  // browser.
  void webLinkClicked(const QUrl& url);
  // WebGL failed on the GPU this run: it is drawn in software from the next
  // start of MitCad (mitcad#1906).
  void gpuFailed();
  // WebGL is off and this run's CEF, started for a tutorial, draws none in
  // software: a restart of MitCad brings it (mitcad#2679).
  void softwareWebglMissing();
  // state: a DownloadState.
  void downloadUpdated(quint32 id, qint64 received, qint64 total, int state, const QString& path,
                       const QString& reason);

protected:
  bool event(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void keyReleaseEvent(QKeyEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void inputMethodEvent(QInputMethodEvent* event) override;
  QVariant inputMethodQuery(Qt::InputMethodQuery query) const override;
  bool focusNextPrevChild(bool next) override;

private slots:
  // The window's scale or screen changed (mitcad#1654): CEF asks for the
  // screen's information again (GetScreenInfo). Invokable by the tests.
  // Never throws (mitcad#2125): a failure is logged once
  // (screenChangeFailed).
  void screenChanged();

private:
  friend class cef::BrowserClient;

  void createBrowser();
  // The tutorials' bridge let go (closeBrowser): its listeners cleared and
  // its handler removed from the router on CEF's UI thread, while CEF runs
  // (mitcad#2394); none after.
  void releaseBridge();
  CefRefPtr<CefBrowserHost> host() const;
  void sendMouse(QMouseEvent* event, bool up, int clicks);
  void sendKey(QKeyEvent* event, bool down);

  // The display's scale handed to CEF (mitcad#1657): the view in physical
  // pixels (viewRect) and the page's zoom (applyZoom).
  double scale() const { return m_scale; }
  // The view's rectangle in CEF's (physical) pixels, at the window's scale,
  // which it takes (the zoom follows soon after when it changed). Each one
  // given is kept with its scale (m_requests, mitcad#1716).
  CefRect viewRect();
  // The screen's rectangle in CEF's (physical) pixels, the whole or its
  // available part: the window's screen, not the view (mitcad#1716).
  CefRect screenRect(bool available) const;
  // Takes the window's scale and tells CEF: the screen (when it or its
  // scale changed since CEF was last told, or always when `forced`), the size,
  // the zoom.
  void applyScale(bool forced = false);
  // The page's zoom set to the scale, unless it is already: after every
  // navigation's commit (Chromium keeps a zoom per site in the browsing
  // profile, which would otherwise apply) and every change of the scale.
  void applyZoom();
  // A screen change that threw (mitcad#2125): logged once
  // ("Component browser: a screen change failed: <reason>").
  void screenChangeFailed(const QString& reason);
  bool m_screenChangeFailureLogged = false;
  // A point of the view in CEF's pixels, and a rectangle of CEF's in the view's.
  CefMouseEvent mouseEventAt(const QPointF& position, Qt::KeyboardModifiers modifiers,
                             Qt::MouseButtons buttons) const;
  QRect fromCef(const QRect& rect) const;

  // From the client (CEF's browser thread, which is Qt's main thread).
  void browserCreated(CefRefPtr<CefBrowser> browser);
  void browserClosing();
  void painted(bool popup, const void* buffer, int width, int height);
  void popupShown(bool show);
  void popupSized(const QRect& rect);
  void imeBoundsChanged(const QRect& caret);
  void pageCommitted();
  void addressChanged(const QString& url);
  void titleChangedTo(const QString& title);
  void loadingChanged(bool loading, bool canGoBack, bool canGoForward);
  void loadEnded(bool ok);
  void cursorChanged(int type);
  // A message of the page's console (`error`: of the error level; `source`
  // and `line`: where it came from): "mitcad:" lines to consoleMessage()
  // unless they are the diagnostics' (the WebGL probe of MitCad's own
  // script, never in a tutorial's page), the rest to the diagnostics
  // (mitcad#1906).
  void logged(bool error, const QString& message, const QString& source, int line);
  // A tutorial page's navigation or window refused (mitcad#2615): a link to
  // the web the user clicked to webLinkClicked(), the rest logged.
  void navigationRefused(const QString& url, bool userGesture);
  QString downloadStarting(std::uint32_t id, const QString& suggestedName, const QUrl& url);
  bool downloadRefused(std::uint32_t id) const { return m_downloads.refused(id); }
  // `reason` in words (the user's), `detail` the log's (the bytes and
  // CEF's interrupt code, mitcad#1716).
  void downloadChanged(std::uint32_t id, qint64 received, qint64 total, DownloadState state, const QString& path,
                       const QString& reason, const QString& detail);

  // A size the view gave CEF, the scale it was given at and the view's own
  // (logical) size then (mitcad#1716).
  struct ViewRequest {
    QSize pixels;
    double scale = 1.0;
    QSize logical;
  };
  // The request a frame of `pixels` came from: the newest of that size (to
  // within CEF's rounding, a pixel); null when none is kept.
  const ViewRequest* requestOf(const QSize& pixels) const;

  CefRefPtr<cef::BrowserClient> m_client;
  // The tutorials' bridge (mitcad#2012): its folder, the router and the
  // handler of this view's browser; none for other views.
  QString m_bridgeFolder;
  CefRefPtr<CefMessageRouterBrowserSide> m_router;
  std::unique_ptr<cef::BridgeHandler> m_bridge;
  // The bridge's calls waiting for what the page logged before them: the
  // page's console lines and its calls reach MitCad by different ways, so a
  // call is answered once a line MitCad's script logs on the page's console
  // after the call (kBridgeCallMarker) is back, which comes after the
  // page's own earlier lines (a page that logs and then leaves the tutorial
  // keeps its line in the log); after a second at the latest.
  struct PendingBridgeCall {
    std::uint64_t id = 0;
    QString request;
    std::function<void(bool ok, const QString& text)> reply;
  };
  void queueBridgeCall(const QString& request, const std::function<void(bool ok, const QString& text)>& reply);
  // Answers the waiting calls up to `id`, in their order.
  void answerBridgeCalls(std::uint64_t id);
  std::deque<PendingBridgeCall> m_pendingCalls;
  std::uint64_t m_lastCallId = 0;
  CefRefPtr<CefBrowser> m_browser;
  bool m_creating = false;
  QUrl m_pending; // loaded once the browser exists
  QUrl m_url;
  QString m_title;
  bool m_canGoBack = false;
  bool m_canGoForward = false;
  QImage m_frame;
  // The scale CEF's pixels are of (mitcad#1657): the window's when CEF last
  // asked for the view's rectangle.
  double m_scale = 1.0;
  // The sizes given to CEF, newest last, the last few dozen (mitcad#1716).
  std::deque<ViewRequest> m_requests;
  // The screen (in CEF's pixels) and the scale CEF was last told of.
  QRect m_screenTold;
  double m_scaleTold = 0.0;
  // The last frame's size and scale the log told (mitcad#1654).
  QString m_frameLogged;
  QPointer<QWindow> m_screenWindow; // whose screenChanged() is connected
  QImage m_popup;
  QRect m_popupRect;
  bool m_popupShown = false;
  QRect m_caret;
  // The downloads by CEF's id (ComponentWebFiles.hpp): the path each was
  // given (CEF asks again when it resumes a broken-off download itself,
  // and an item interrupted before it wrote anything reports no path,
  // mitcad#1716), those refused, and which reports are told: only those of
  // a download this view started, until its end (mitcad#2281, mitcad#2289:
  // CEF reports an ended item again, and items this view never started;
  // told, the import read a file that was gone).
  WebDownloadReports m_downloads;
  // What the log said last of each download.
  struct DownloadLog {
    bool seen = false;
    DownloadState state = DownloadState::InProgress;
    int tenth = 0;
  };
  std::map<std::uint32_t, DownloadLog> m_downloadLog;
};

} // namespace mitcad
