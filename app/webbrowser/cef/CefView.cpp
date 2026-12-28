// SPDX-License-Identifier: MIT
// A CEF browser shown in a Qt widget (mitcad#1579): see CefView.hpp.
#include "CefView.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include <QClipboard>
#include <QCursor>
#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QFocusEvent>
#include <QGuiApplication>
#include <QHideEvent>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QPainter>
#include <QPaintEvent>
#include <QResizeEvent>
#include <QTimer>
#include <QScreen>
#include <QShowEvent>
#include <QWheelEvent>
#include <QWindow>
#include <QtLogging>

#include "../../mcp/LogNames.hpp"
#include "CefBridge.hpp"
#include "CefBridgeConfig.hpp"
#include "CefEngine.hpp"
#include "webbrowser/BrowserDiagnostics.hpp"
#include "webbrowser/BrowserKeys.hpp"
#include "webbrowser/ComponentWebFiles.hpp"
#include "webbrowser/TutorialPageRules.hpp"
#include "include/cef_client.h"
#include "include/cef_context_menu_handler.h"
#include "include/cef_cookie.h"
#include "include/cef_display_handler.h"
#include "include/cef_dialog_handler.h"
#include "include/cef_download_handler.h"
#include "include/cef_jsdialog_handler.h"
#include "include/cef_life_span_handler.h"
#include "include/cef_load_handler.h"
#include "include/cef_parser.h"
#include "include/cef_permission_handler.h"
#include "include/cef_render_handler.h"
#include "include/cef_request.h"
#include "include/cef_request_handler.h"
#include "include/cef_request_context.h"
#include "include/cef_resource_request_handler.h"
#include "include/cef_stream.h"
#include "include/cef_task.h"
#include "include/wrapper/cef_stream_resource_handler.h"

namespace mitcad {

namespace cef {

// A browser whose view went while it was being made, closed from a task of
// its own (BrowserClient::OnAfterCreated, mitcad#5139).
class CloseMadeBrowser : public CefTask {
public:
  explicit CloseMadeBrowser(CefRefPtr<CefBrowser> browser) : m_browser(browser) {}

  void Execute() override {
    if (CefRefPtr<CefBrowserHost> host = m_browser->GetHost()) {
      host->CloseBrowser(true);
    }
    m_browser = nullptr;
  }

private:
  CefRefPtr<CefBrowser> m_browser;
  IMPLEMENT_REFCOUNTING(CloseMadeBrowser);
};

// The browser's handlers, held by CEF; they reach the view while it lives
// (detach() when it goes).
class BrowserClient : public CefClient,
                      public CefRenderHandler,
                      public CefDisplayHandler,
                      public CefLoadHandler,
                      public CefLifeSpanHandler,
                      public CefDownloadHandler,
                      public CefContextMenuHandler,
                      public CefRequestHandler,
                      public CefResourceRequestHandler,
                      public CefDialogHandler,
                      public CefJSDialogHandler,
                      public CefPermissionHandler {
public:
  explicit BrowserClient(CefView* view) : m_view(view) {}
  void detach() { m_view = nullptr; }
  // The tutorials' bridge (mitcad#2012): the router of a tutorial page's
  // browser, told of its messages, navigations and end.
  void setRouter(CefRefPtr<CefMessageRouterBrowserSide> router) { m_router = router; }
  // The tutorial pages' strict policy (mitcad#2401, CefBridgeConfig.hpp's
  // kTutorialPolicy) and what such a browser refuses (mitcad#2615): the file
  // address prefix of the tutorial's own folder, set before the browser is
  // made and never changed (it is read on CEF's IO thread).
  void setTutorialPrefix(const std::string& prefix) { m_tutorialPrefix = prefix; }
  bool tutorial() const { return !m_tutorialPrefix.empty(); }

  // CefRequestHandler: a tutorial's browser handles its own requests.
  CefRefPtr<CefResourceRequestHandler> GetResourceRequestHandler(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>,
                                                                 CefRefPtr<CefRequest>, bool, bool, const CefString&,
                                                                 bool&) override {
    return m_tutorialPrefix.empty() ? nullptr : this;
  }

  // CefResourceRequestHandler (IO thread): a tutorial page loads nothing
  // from outside its folder, neither from the web nor other local files
  // (pictures of data: and blob: addresses are the page's own); the
  // page itself is never one outside it (OnBeforeBrowse, mitcad#2615).
  ReturnValue OnBeforeResourceLoad(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, CefRefPtr<CefRequest> request,
                                   CefRefPtr<CefCallback>) override {
    const std::string url = request->GetURL().ToString();
    if (tutorialAddress(url, request->GetResourceType() == RT_MAIN_FRAME)) {
      return RV_CONTINUE;
    }
    qInfo().noquote() << QStringLiteral("Tutorial page: refused a request outside the tutorial's folder: %1")
                             .arg(tutorialrules::logSafeText(QString::fromStdString(url), 200));
    return RV_CANCEL;
  }

  // The tutorial's own files with the strict policy as their header.
  CefRefPtr<CefResourceHandler> GetResourceHandler(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>,
                                                   CefRefPtr<CefRequest> request) override {
    const std::string url = request->GetURL().ToString();
    if (!bridgePrefixMatches(url, m_tutorialPrefix)) {
      return nullptr;
    }
    const QString path = QUrl(QString::fromStdString(url)).toLocalFile();
    const QFileInfo info(path);
    if (path.isEmpty() || !info.isFile()) {
      return nullptr;
    }
    CefRefPtr<CefStreamReader> stream = CefStreamReader::CreateForFile(CefString(path.toStdString()));
    if (stream == nullptr) {
      return nullptr;
    }
    std::string mime = CefGetMimeType(CefString(info.suffix().toLower().toStdString())).ToString();
    if (mime.empty()) {
      mime = "application/octet-stream";
    }
    CefResponse::HeaderMap headers;
    headers.insert({CefString("Content-Security-Policy"), CefString(kTutorialPolicy)});
    headers.insert({CefString("X-Content-Type-Options"), CefString("nosniff")});
    headers.insert({CefString("Cache-Control"), CefString("no-store")});
    return new CefStreamResourceHandler(200, CefString("OK"), CefString(mime), headers, stream);
  }

  // A tutorial's browser (mitcad#2615): no file dialog (a page would read
  // the file chosen), no alert, confirm or prompt in MitCad's name, no
  // camera, microphone, location or other permission.
  CefRefPtr<CefDialogHandler> GetDialogHandler() override { return tutorial() ? this : nullptr; }
  CefRefPtr<CefJSDialogHandler> GetJSDialogHandler() override { return tutorial() ? this : nullptr; }
  CefRefPtr<CefPermissionHandler> GetPermissionHandler() override { return tutorial() ? this : nullptr; }
  bool OnFileDialog(CefRefPtr<CefBrowser>, FileDialogMode, const CefString&, const CefString&,
                    const std::vector<CefString>&, const std::vector<CefString>&, const std::vector<CefString>&,
                    CefRefPtr<CefFileDialogCallback> callback) override {
    qInfo().noquote() << QStringLiteral("Tutorial page: refused a file dialog");
    callback->Cancel();
    return true;
  }
  bool OnJSDialog(CefRefPtr<CefBrowser>, const CefString&, JSDialogType, const CefString&, const CefString&,
                  CefRefPtr<CefJSDialogCallback>, bool& suppressMessage) override {
    qInfo().noquote() << QStringLiteral("Tutorial page: refused a script's dialog");
    suppressMessage = true;
    return false;
  }
  bool OnBeforeUnloadDialog(CefRefPtr<CefBrowser>, const CefString&, bool,
                            CefRefPtr<CefJSDialogCallback> callback) override {
    // The page never keeps the user from leaving it.
    callback->Continue(true, CefString());
    return true;
  }
  bool OnRequestMediaAccessPermission(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, const CefString&, uint32_t,
                                      CefRefPtr<CefMediaAccessCallback> callback) override {
    qInfo().noquote() << QStringLiteral("Tutorial page: refused the camera or microphone");
    callback->Cancel();
    return true;
  }
  bool OnShowPermissionPrompt(CefRefPtr<CefBrowser>, uint64_t, const CefString&, uint32_t,
                              CefRefPtr<CefPermissionPromptCallback> callback) override {
    qInfo().noquote() << QStringLiteral("Tutorial page: refused a permission");
    callback->Continue(CEF_PERMISSION_RESULT_DENY);
    return true;
  }

  // CefLifeSpanHandler: a tutorial page opens no window or tab of its own
  // (mitcad#2615); a link to the web the user clicked goes to the view,
  // which hands it to the system's browser after the user's yes.
  bool OnBeforePopup(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, int, const CefString& targetUrl, const CefString&,
                     cef_window_open_disposition_t, bool userGesture, const CefPopupFeatures&, CefWindowInfo&,
                     CefRefPtr<CefClient>&, CefBrowserSettings&, CefRefPtr<CefDictionaryValue>&, bool*) override {
    if (!tutorial()) {
      return false;
    }
    refused(targetUrl.ToString(), userGesture);
    return true;
  }
  // CefRequestHandler: a link opened in a new tab (a middle click), as a popup.
  bool OnOpenURLFromTab(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, const CefString& targetUrl,
                        cef_window_open_disposition_t, bool userGesture) override {
    if (!tutorial()) {
      return false;
    }
    refused(targetUrl.ToString(), userGesture);
    return true;
  }

  bool OnProcessMessageReceived(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, CefProcessId source,
                                CefRefPtr<CefProcessMessage> message) override {
    return m_router && m_router->OnProcessMessageReceived(browser, frame, source, message);
  }
  // A page's process that ended by itself, not by its browser's closing: named
  // in the log, where the UI tests read it (tools/ui_web_helpers.py,
  // mitcad#6810).
  void OnRenderProcessTerminated(CefRefPtr<CefBrowser> browser, TerminationStatus status, int code,
                                 const CefString& reason) override {
    const bool onSignal =
        status == TS_PROCESS_CRASHED || status == TS_PROCESS_WAS_KILLED || status == TS_PROCESS_OOM;
    qInfo().noquote() << QStringLiteral("Component browser: a page's process ended %1 (code %2, %3)")
                             .arg(onSignal ? QStringLiteral("on a signal") : QStringLiteral("unexpectedly"))
                             .arg(code)
                             .arg(QString::fromStdString(reason.ToString()));
    if (m_router) {
      m_router->OnRenderProcessTerminated(browser);
    }
  }

  CefRefPtr<CefRenderHandler> GetRenderHandler() override { return this; }
  CefRefPtr<CefDisplayHandler> GetDisplayHandler() override { return this; }
  CefRefPtr<CefLoadHandler> GetLoadHandler() override { return this; }
  CefRefPtr<CefLifeSpanHandler> GetLifeSpanHandler() override { return this; }
  CefRefPtr<CefDownloadHandler> GetDownloadHandler() override { return this; }
  CefRefPtr<CefContextMenuHandler> GetContextMenuHandler() override { return this; }
  CefRefPtr<CefRequestHandler> GetRequestHandler() override { return this; }

  // CefRequestHandler: every navigation of the main frame, for the log (a
  // link that ends in neither a page nor a download shows there). A
  // tutorial's page stays in its folder (mitcad#2615): a navigation of any
  // frame elsewhere is refused (by a script or a link), a link to the web
  // the user clicked goes to the system's browser after the user's yes.
  bool OnBeforeBrowse(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, CefRefPtr<CefRequest> request,
                      bool userGesture, bool redirect) override {
    if (tutorial()) {
      const std::string url = request->GetURL().ToString();
      if (!tutorialAddress(url, frame->IsMain())) {
        refused(url, userGesture && frame->IsMain() && !redirect);
        return true;
      }
    }
    if (m_router) {
      m_router->OnBeforeBrowse(browser, frame);
    }
    if (frame->IsMain()) {
      qDebug().noquote() << QStringLiteral("Component browser navigates to %1 (%2%3)")
                                .arg(QString::fromStdString(request->GetURL().ToString()),
                                     userGesture ? QStringLiteral("a user's gesture") : QStringLiteral("no gesture"),
                                     redirect ? QStringLiteral(", redirected") : QString());
    }
    return false;
  }

  // CefRenderHandler: the view in physical pixels at a scale of 1, the
  // page's zoom the display's scale (mitcad#1657, CefView.hpp). It cannot
  // scale twice where a CEF would honour the screen's scale (macOS's Retina
  // included): the scale CEF is given is 1 everywhere.
  void GetViewRect(CefRefPtr<CefBrowser>, CefRect& rect) override {
    rect = m_view != nullptr ? m_view->viewRect() : CefRect(0, 0, 1, 1);
  }
  bool GetScreenInfo(CefRefPtr<CefBrowser> browser, CefScreenInfo& info) override {
    if (m_view == nullptr) {
      return false;
    }
    // The view's size and scale taken (and kept for the frames) as
    // GetViewRect does; the screen is the window's own, in CEF's pixels, so
    // that a resize of the view changes nothing of it (mitcad#1716).
    CefRect rect;
    GetViewRect(browser, rect);
    info.device_scale_factor = 1.0f;
    info.rect = m_view->screenRect(false);
    info.available_rect = m_view->screenRect(true);
    return true;
  }
  bool GetScreenPoint(CefRefPtr<CefBrowser>, int viewX, int viewY, int& screenX, int& screenY) override {
    if (m_view == nullptr) {
      return false;
    }
    // CEF's screen is of physical pixels as its view.
    const double scale = m_view->scale();
    const QPoint point = m_view->mapToGlobal(QPointF(viewX / scale, viewY / scale)).toPoint();
    screenX = static_cast<int>(std::lround(point.x() * scale));
    screenY = static_cast<int>(std::lround(point.y() * scale));
    return true;
  }
  void OnPaint(CefRefPtr<CefBrowser>, PaintElementType type, const RectList&, const void* buffer, int width,
               int height) override {
    if (m_view != nullptr) {
      m_view->painted(type == PET_POPUP, buffer, width, height);
    }
  }
  void OnPopupShow(CefRefPtr<CefBrowser>, bool show) override {
    if (m_view != nullptr) {
      m_view->popupShown(show);
    }
  }
  void OnPopupSize(CefRefPtr<CefBrowser>, const CefRect& rect) override {
    if (m_view != nullptr) {
      m_view->popupSized(m_view->fromCef(QRect(rect.x, rect.y, rect.width, rect.height)));
    }
  }
  void OnImeCompositionRangeChanged(CefRefPtr<CefBrowser>, const CefRange&, const RectList& bounds) override {
    if (m_view != nullptr && !bounds.empty()) {
      const CefRect& last = bounds.back();
      m_view->imeBoundsChanged(m_view->fromCef(QRect(last.x, last.y, last.width, last.height)));
    }
  }

  // CefDisplayHandler
  void OnAddressChange(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame> frame, const CefString& url) override {
    if (m_view != nullptr && frame->IsMain()) {
      m_view->addressChanged(QString::fromStdString(url.ToString()));
    }
  }
  void OnTitleChange(CefRefPtr<CefBrowser>, const CefString& title) override {
    if (m_view != nullptr) {
      m_view->titleChangedTo(QString::fromStdString(title.ToString()));
    }
  }
  bool OnConsoleMessage(CefRefPtr<CefBrowser>, cef_log_severity_t level, const CefString& message,
                        const CefString& source, int line) override {
    if (m_view != nullptr) {
      m_view->logged(level == LOGSEVERITY_ERROR || level == LOGSEVERITY_FATAL,
                     QString::fromStdString(message.ToString()), QString::fromStdString(source.ToString()), line);
    }
    return false;
  }
  bool OnCursorChange(CefRefPtr<CefBrowser>, CefCursorHandle, cef_cursor_type_t type, const CefCursorInfo&) override {
    if (m_view != nullptr) {
      m_view->cursorChanged(static_cast<int>(type));
    }
    return true;
  }

  // CefLoadHandler
  void OnLoadingStateChange(CefRefPtr<CefBrowser>, bool loading, bool canGoBack, bool canGoForward) override {
    qDebug().noquote() << QStringLiteral("Component browser loading: %1").arg(loading ? QStringLiteral("yes") : QStringLiteral("no"));
    if (m_view != nullptr) {
      m_view->loadingChanged(loading, canGoBack, canGoForward);
    }
  }
  void OnLoadStart(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame> frame, TransitionType) override {
    if (m_view != nullptr && frame->IsMain()) {
      m_view->pageCommitted();
    }
  }
  void OnLoadEnd(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame> frame, int status) override {
    if (frame->IsMain()) {
      qDebug().noquote() << QStringLiteral("Component browser load end %1 (status %2)")
                                .arg(QString::fromStdString(frame->GetURL().ToString()))
                                .arg(status);
    }
    if (m_view != nullptr && frame->IsMain()) {
      m_view->loadEnded(true);
    }
  }
  void OnLoadError(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame> frame, ErrorCode code, const CefString& text,
                   const CefString& failed) override {
    // A download is no failed page (it aborts the navigation).
    if (m_view != nullptr && frame->IsMain() && code != ERR_ABORTED) {
      qDebug().noquote() << QStringLiteral("Component browser page error %1 (%2): %3")
                                .arg(static_cast<int>(code))
                                .arg(QString::fromStdString(text.ToString()), QString::fromStdString(failed.ToString()));
      m_view->loadEnded(false);
    }
  }

  // CefLifeSpanHandler
  void OnAfterCreated(CefRefPtr<CefBrowser> browser) override {
    browserCreated(browser);
    if (m_view != nullptr) {
      m_view->browserCreated(browser);
    } else {
      // The view went while the browser was being made (another tutorial
      // replaced it, or it was left or closed while its page was being
      // made; mitcad#5139). Closed in a task of its own once CEF's creation
      // has returned, never from within it; the shutdown waits for it.
      qInfo().noquote() << QStringLiteral("Component browser: a browser made after its view went is closed");
      if (!CefPostTask(TID_UI, new CloseMadeBrowser(browser))) {
        browser->GetHost()->CloseBrowser(true);
      }
    }
  }
  void OnBeforeClose(CefRefPtr<CefBrowser> browser) override {
    const bool tutorial = m_router != nullptr;
    if (m_router) {
      m_router->OnBeforeClose(browser);
      m_router = nullptr;
    }
    if (m_view != nullptr) {
      m_view->browserClosing();
    }
    browserClosed(browser, tutorial);
  }

  // CefDownloadHandler
  bool OnBeforeDownload(CefRefPtr<CefBrowser>, CefRefPtr<CefDownloadItem> item, const CefString& suggestedName,
                        CefRefPtr<CefBeforeDownloadCallback> callback) override {
    const QString path = m_view != nullptr
                             ? m_view->downloadStarting(item->GetId(), QString::fromStdString(suggestedName.ToString()),
                                                        QUrl(QString::fromStdString(item->GetURL().ToString())))
                             : QString();
    if (!path.isEmpty()) {
      // No dialog: MitCad's own temporary folder (made by the owner), the
      // full path in the platform's own form.
      const QString target = QDir::toNativeSeparators(QFileInfo(path).absoluteFilePath());
      QDir().mkpath(QFileInfo(target).absolutePath());
      qDebug().noquote() << QStringLiteral("Component browser download %1: continued into %2").arg(item->GetId()).arg(target);
      callback->Continue(target.toStdString(), false);
    } else {
      qDebug().noquote() << QStringLiteral("Component browser download %1: not continued (refused)").arg(item->GetId());
    }
    // Handled here either way: a refused one is never continued, and is
    // canceled as soon as it reports.
    return true;
  }
  void OnDownloadUpdated(CefRefPtr<CefBrowser>, CefRefPtr<CefDownloadItem> item,
                         CefRefPtr<CefDownloadItemCallback> callback) override {
    if (m_view == nullptr || m_view->downloadRefused(item->GetId())) {
      if (item->IsInProgress()) {
        callback->Cancel();
      }
      return;
    }
    CefView::DownloadState state = CefView::DownloadState::InProgress;
    QString reason;
    QString detail;
    if (item->IsComplete()) {
      state = CefView::DownloadState::Complete;
    } else if (item->IsCanceled()) {
      state = CefView::DownloadState::Canceled;
    } else if (item->IsInterrupted() || !item->IsInProgress()) {
      // Stopped, neither complete nor canceled: interrupted, after any
      // number of bytes (none too). Why in words for the user, CEF's code
      // only for the log (mitcad#1716).
      state = CefView::DownloadState::Failed;
      const int code = static_cast<int>(item->GetInterruptReason());
      reason = webDownloadFailure(code);
      detail = QStringLiteral("interrupted after %1 bytes (reason %2)").arg(item->GetReceivedBytes()).arg(code);
    }
    m_view->downloadChanged(item->GetId(), item->GetReceivedBytes(), item->GetTotalBytes(), state,
                            QString::fromStdString(item->GetFullPath().ToString()), reason, detail);
  }

  // CefContextMenuHandler: no Chromium menu (an off-screen browser cannot
  // show one).
  void OnBeforeContextMenu(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, CefRefPtr<CefContextMenuParams>,
                           CefRefPtr<CefMenuModel> model) override {
    model->Clear();
  }

private:
  // Whether a tutorial's browser may load `url`: a file of its folder, the
  // empty page it starts with (a page, not a part of one), a picture of the
  // page's own (data:, blob:; not a page).
  bool tutorialAddress(const std::string& url, bool page) const {
    if (bridgePrefixMatches(url, m_tutorialPrefix)) {
      return true;
    }
    if (page) {
      return url == "about:blank";
    }
    return url.rfind("data:", 0) == 0 || url.rfind("blob:", 0) == 0;
  }
  // A navigation or a window refused: told to the view from the event loop
  // (never from within CEF's call, which must not show a dialog).
  void refused(const std::string& url, bool userGesture) {
    if (m_view == nullptr) {
      return;
    }
    const QString address = QString::fromStdString(url);
    QPointer<CefView> view(m_view);
    QTimer::singleShot(0, m_view, [view, address, userGesture] {
      if (!view.isNull()) {
        view->navigationRefused(address, userGesture);
      }
    });
  }

  CefView* m_view;
  CefRefPtr<CefMessageRouterBrowserSide> m_router;
  std::string m_tutorialPrefix;
  IMPLEMENT_REFCOUNTING(BrowserClient);
};

} // namespace cef

namespace {

// The flags of CEF's events from Qt's modifiers and buttons. On macOS, Qt's
// Control is the Command key and Meta the Control key.
std::uint32_t modifiersOf(Qt::KeyboardModifiers modifiers, Qt::MouseButtons buttons = Qt::NoButton) {
  std::uint32_t flags = 0;
  if (modifiers.testFlag(Qt::ShiftModifier)) {
    flags |= EVENTFLAG_SHIFT_DOWN;
  }
#if defined(__APPLE__)
  if (modifiers.testFlag(Qt::ControlModifier)) {
    flags |= EVENTFLAG_COMMAND_DOWN;
  }
  if (modifiers.testFlag(Qt::MetaModifier)) {
    flags |= EVENTFLAG_CONTROL_DOWN;
  }
#else
  if (modifiers.testFlag(Qt::ControlModifier)) {
    flags |= EVENTFLAG_CONTROL_DOWN;
  }
#endif
  if (modifiers.testFlag(Qt::AltModifier)) {
    flags |= EVENTFLAG_ALT_DOWN;
  }
  if (modifiers.testFlag(Qt::KeypadModifier)) {
    flags |= EVENTFLAG_IS_KEY_PAD;
  }
  if (buttons.testFlag(Qt::LeftButton)) {
    flags |= EVENTFLAG_LEFT_MOUSE_BUTTON;
  }
  if (buttons.testFlag(Qt::MiddleButton)) {
    flags |= EVENTFLAG_MIDDLE_MOUSE_BUTTON;
  }
  if (buttons.testFlag(Qt::RightButton)) {
    flags |= EVENTFLAG_RIGHT_MOUSE_BUTTON;
  }
  return flags;
}

// The zoom level of a zoom factor: Chromium's levels are powers of 1.2.
double zoomLevelOf(double factor) { return std::log(factor) / std::log(1.2); }

// The Windows virtual key code of a Qt key, which CEF takes on every
// platform (windows_key_code); 0 for a key it has none for.
int windowsKeyCode(int key) {
  if ((key >= Qt::Key_A && key <= Qt::Key_Z) || (key >= Qt::Key_0 && key <= Qt::Key_9)) {
    return key; // 'A'..'Z', '0'..'9'
  }
  if (key >= Qt::Key_F1 && key <= Qt::Key_F24) {
    return 0x70 + (key - Qt::Key_F1);
  }
  switch (key) {
  case Qt::Key_Backspace: return 0x08;
  case Qt::Key_Tab:
  case Qt::Key_Backtab: return 0x09;
  case Qt::Key_Return:
  case Qt::Key_Enter: return 0x0D;
  case Qt::Key_Shift: return 0x10;
  case Qt::Key_Control: return 0x11;
  case Qt::Key_Alt: return 0x12;
  case Qt::Key_Pause: return 0x13;
  case Qt::Key_CapsLock: return 0x14;
  case Qt::Key_Escape: return 0x1B;
  case Qt::Key_Space: return 0x20;
  case Qt::Key_PageUp: return 0x21;
  case Qt::Key_PageDown: return 0x22;
  case Qt::Key_End: return 0x23;
  case Qt::Key_Home: return 0x24;
  case Qt::Key_Left: return 0x25;
  case Qt::Key_Up: return 0x26;
  case Qt::Key_Right: return 0x27;
  case Qt::Key_Down: return 0x28;
  case Qt::Key_Print: return 0x2C;
  case Qt::Key_Insert: return 0x2D;
  case Qt::Key_Delete: return 0x2E;
  case Qt::Key_Meta: return 0x5B;
  case Qt::Key_Menu: return 0x5D;
  case Qt::Key_NumLock: return 0x90;
  case Qt::Key_ScrollLock: return 0x91;
  case Qt::Key_Semicolon:
  case Qt::Key_Colon: return 0xBA;
  case Qt::Key_Plus:
  case Qt::Key_Equal: return 0xBB;
  case Qt::Key_Comma:
  case Qt::Key_Less: return 0xBC;
  case Qt::Key_Minus:
  case Qt::Key_Underscore: return 0xBD;
  case Qt::Key_Period:
  case Qt::Key_Greater: return 0xBE;
  case Qt::Key_Slash:
  case Qt::Key_Question: return 0xBF;
  case Qt::Key_QuoteLeft:
  case Qt::Key_AsciiTilde: return 0xC0;
  case Qt::Key_BracketLeft:
  case Qt::Key_BraceLeft: return 0xDB;
  case Qt::Key_Backslash:
  case Qt::Key_Bar: return 0xDC;
  case Qt::Key_BracketRight:
  case Qt::Key_BraceRight: return 0xDD;
  case Qt::Key_Apostrophe:
  case Qt::Key_QuoteDbl: return 0xDE;
  default: return 0;
  }
}

Qt::CursorShape cursorShape(int type) {
  switch (static_cast<cef_cursor_type_t>(type)) {
  case CT_CROSS: return Qt::CrossCursor;
  case CT_HAND: return Qt::PointingHandCursor;
  case CT_IBEAM: return Qt::IBeamCursor;
  case CT_WAIT: return Qt::WaitCursor;
  case CT_HELP: return Qt::WhatsThisCursor;
  case CT_EASTWESTRESIZE: return Qt::SizeHorCursor;
  case CT_NORTHSOUTHRESIZE: return Qt::SizeVerCursor;
  case CT_NORTHEASTSOUTHWESTRESIZE: return Qt::SizeBDiagCursor;
  case CT_NORTHWESTSOUTHEASTRESIZE: return Qt::SizeFDiagCursor;
  case CT_MOVE: return Qt::SizeAllCursor;
  case CT_PROGRESS: return Qt::BusyCursor;
  case CT_NOTALLOWED: return Qt::ForbiddenCursor;
  case CT_GRAB: return Qt::OpenHandCursor;
  case CT_GRABBING: return Qt::ClosedHandCursor;
  case CT_NONE: return Qt::BlankCursor;
  default: return Qt::ArrowCursor;
  }
}

// The invalid range: none given.
CefRange noRange() { return CefRange(UINT32_MAX, UINT32_MAX); }

// The line MitCad's script logs on a tutorial page's console after a call
// of its bridge, with the call's number (CefView::queueBridgeCall).
constexpr char kBridgeCallMarker[] = "mitcad:bridge-call:";
// How long a call waits for it at most, in milliseconds.
constexpr int kBridgeCallWaitMs = 1000;

} // namespace

CefView::CefView(QWidget* parent) : CefView(parent, QString()) {}

CefView::CefView(QWidget* parent, const QString& bridgeFolder)
    : QWidget(parent), m_bridgeFolder(bridgeFolder), m_scale(devicePixelRatioF()) {
  if (!m_bridgeFolder.isEmpty()) {
    // The bridge's calls answered from the event loop, while this view
    // lives (mitcad#2012), after what the page logged before them.
    m_bridge = std::make_unique<cef::BridgeHandler>(
        m_bridgeFolder, [this](const QString& request, cef::BridgeHandler::Reply reply) {
          QTimer::singleShot(0, this, [this, request, reply] { queueBridgeCall(request, reply); });
        });
    m_router = CefMessageRouterBrowserSide::Create(cef::bridgeRouterConfig());
    m_router->AddHandler(m_bridge.get(), false);
  }
  setFocusPolicy(Qt::StrongFocus);
  setMouseTracking(true);
  setAttribute(Qt::WA_InputMethodEnabled, true);
  setAttribute(Qt::WA_OpaquePaintEvent, true);
  cef::addView(this);
  createBrowser();
}

CefView::~CefView() {
  // The bridge is let go in closeBrowser: here when the view goes while CEF
  // runs, else already at CEF's shutdown (mitcad#2394).
  closeBrowser();
  cef::removeView(this);
}

void CefView::queueBridgeCall(const QString& request,
                              const std::function<void(bool ok, const QString& text)>& reply) {
  const std::uint64_t id = ++m_lastCallId;
  m_pendingCalls.push_back({id, request, reply});
  // Console lines of one frame arrive in their order: the marker comes back
  // after every line the page logged before its call.
  runJavaScript(QStringLiteral("console.log('%1%2');").arg(QLatin1String(kBridgeCallMarker)).arg(id));
  QTimer::singleShot(kBridgeCallWaitMs, this, [this, id] { answerBridgeCalls(id); });
}

void CefView::answerBridgeCalls(std::uint64_t id) {
  const QPointer<CefView> alive(this);
  while (!m_pendingCalls.empty() && m_pendingCalls.front().id <= id) {
    const PendingBridgeCall call = m_pendingCalls.front();
    m_pendingCalls.pop_front();
    QString answer;
    QString error;
    const bool ok = bridgeCall && bridgeCall(call.request, &answer, &error);
    if (alive.isNull()) {
      return;
    }
    if (ok) {
      call.reply(true, answer);
    } else {
      call.reply(false, error.isEmpty() ? QStringLiteral("The tutorial's call was not answered") : error);
    }
  }
}

void CefView::sendBridgeEvent(const QString& json) {
  if (m_bridge) {
    m_bridge->send(json);
  }
}

void CefView::createBrowser() {
  if (m_creating || m_browser || !cef::engineRunning()) {
    return;
  }
  m_creating = true;
  m_client = new cef::BrowserClient(this);
  // A tutorial's page: the renderer makes the bridge in the frames of its
  // folder only (mitcad#2012).
  CefRefPtr<CefDictionaryValue> extra;
  CefRefPtr<CefRequestContext> context;
  CefBrowserSettings settings;
  if (m_router) {
    m_client->setRouter(m_router);
    // Its own files under the strict policy (mitcad#2401), and nothing
    // outside its folder (mitcad#2615).
    m_client->setTutorialPrefix(cef::bridgePrefix(m_bridgeFolder));
    extra = CefDictionaryValue::Create();
    extra->SetString(cef::kBridgePrefixKey, cef::bridgePrefix(m_bridgeFolder));
    // A request context of its own, in memory (mitcad#2615): no cookies,
    // storage or cache shared with Component from Web or another tutorial.
    context = cef::tutorialRequestContext();
    // No WebGL: a tutorial page needs none, and its software rasteriser
    // (allowed for the supplier sites, CefEngine.cpp) is no surface for it.
    settings.webgl = STATE_DISABLED;
  } else {
    context = cef::requestContext();
  }
  CefWindowInfo info;
  info.SetAsWindowless(kNullWindowHandle);
  // Painted from OnPaint's buffer, never a shared GPU texture.
  info.shared_texture_enabled = false;
  settings.windowless_frame_rate = 30;
  settings.background_color = CefColorSetARGB(255, 255, 255, 255);
  // Counted until OnAfterCreated: CEF ends only after it (mitcad#5139).
  cef::browserCreating(true);
  if (!CefBrowserHost::CreateBrowser(info, m_client, CefString("about:blank"), settings, extra, context)) {
    qWarning().noquote() << QStringLiteral("Component browser: CEF did not make the browser");
    m_creating = false;
    cef::browserCreating(false);
  }
  cef::pumpSoon();
}

CefRefPtr<CefBrowserHost> CefView::host() const { return m_browser ? m_browser->GetHost() : nullptr; }

// --- The display's scale (mitcad#1657) -----------------------------------------

CefRect CefView::viewRect() {
  const double ratio = devicePixelRatioF();
  if (std::abs(ratio - m_scale) > 1e-9) {
    m_scale = ratio;
    // Not from within CEF's call: the zoom once it has returned.
    QMetaObject::invokeMethod(this, &CefView::applyZoom, Qt::QueuedConnection);
  }
  const CefRect rect(0, 0, std::max(1, static_cast<int>(std::lround(width() * m_scale))),
                     std::max(1, static_cast<int>(std::lround(height() * m_scale))));
  // Kept with its scale: a frame of this size was painted at it
  // (mitcad#1716). The same size asked again at the same scale is kept once.
  const QSize pixels(rect.width, rect.height);
  if (m_requests.empty() || m_requests.back().pixels != pixels ||
      std::abs(m_requests.back().scale - m_scale) > 1e-9) {
    m_requests.push_back(ViewRequest{pixels, m_scale, size()});
    constexpr std::size_t kKept = 64;
    while (m_requests.size() > kKept) {
      m_requests.pop_front();
    }
  }
  return rect;
}

CefRect CefView::screenRect(bool available) const {
  const QWindow* screenWindow = window()->windowHandle();
  const QScreen* shown = screenWindow != nullptr ? screenWindow->screen() : screen();
  if (shown == nullptr) {
    return CefRect(0, 0, std::max(1, static_cast<int>(std::lround(width() * m_scale))),
                   std::max(1, static_cast<int>(std::lround(height() * m_scale))));
  }
  // In CEF's pixels, as GetScreenPoint's points.
  const QRect area = available ? shown->availableGeometry() : shown->geometry();
  return CefRect(static_cast<int>(std::lround(area.x() * m_scale)), static_cast<int>(std::lround(area.y() * m_scale)),
                 std::max(1, static_cast<int>(std::lround(area.width() * m_scale))),
                 std::max(1, static_cast<int>(std::lround(area.height() * m_scale))));
}

const CefView::ViewRequest* CefView::requestOf(const QSize& pixels) const {
  // The newest of the same size first, then one a pixel off (CEF's rounding).
  for (auto it = m_requests.rbegin(); it != m_requests.rend(); ++it) {
    if (it->pixels == pixels) {
      return &*it;
    }
  }
  for (auto it = m_requests.rbegin(); it != m_requests.rend(); ++it) {
    if (std::abs(it->pixels.width() - pixels.width()) <= 1 && std::abs(it->pixels.height() - pixels.height()) <= 1) {
      return &*it;
    }
  }
  return nullptr;
}

void CefView::applyScale(bool forced) {
  m_scale = devicePixelRatioF();
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    // The screen's information only when the screen or its scale changed
    // (mitcad#1716): a show on the same screen tells CEF the size only.
    const CefRect screenArea = screenRect(false);
    const QRect area(screenArea.x, screenArea.y, screenArea.width, screenArea.height);
    if (forced || area != m_screenTold || std::abs(m_scale - m_scaleTold) > 1e-9) {
      m_screenTold = area;
      m_scaleTold = m_scale;
      browserHost->NotifyScreenInfoChanged();
    }
    browserHost->WasResized();
  }
  applyZoom();
}

void CefView::applyZoom() {
  CefRefPtr<CefBrowserHost> browserHost = host();
  if (!browserHost) {
    return;
  }
  // The display's scale as the page's zoom. Chromium keeps a zoom per site
  // (a stored one applies as a page of the site commits) and none other
  // is offered: the display's is set again.
  const double level = zoomLevelOf(m_scale);
  if (std::abs(browserHost->GetZoomLevel() - level) > 1e-6) {
    browserHost->SetZoomLevel(level);
    // A browser without its main frame yet (or no more) has no address.
    const CefRefPtr<CefFrame> mainFrame = m_browser->GetMainFrame();
    const QString address =
        mainFrame ? QString::fromStdString(mainFrame->GetURL().ToString()).left(60) : QString();
    qDebug().noquote() << QStringLiteral("Component browser zoom: %1 for %2")
                              .arg(m_scale, 0, 'f', 2)
                              .arg(address.isEmpty() ? QStringLiteral("the new browser") : address);
  }
}

CefMouseEvent CefView::mouseEventAt(const QPointF& position, Qt::KeyboardModifiers modifiers,
                                    Qt::MouseButtons buttons) const {
  CefMouseEvent event;
  event.x = static_cast<int>(std::lround(position.x() * m_scale));
  event.y = static_cast<int>(std::lround(position.y() * m_scale));
  event.modifiers = modifiersOf(modifiers, buttons);
  return event;
}

QRect CefView::fromCef(const QRect& rect) const {
  return QRect(static_cast<int>(std::lround(rect.x() / m_scale)), static_cast<int>(std::lround(rect.y() / m_scale)),
               static_cast<int>(std::lround(rect.width() / m_scale)),
               static_cast<int>(std::lround(rect.height() / m_scale)));
}

void CefView::releaseBridge() {
  // The waiting calls go unanswered: their page goes.
  m_pendingCalls.clear();
  if (!m_router) {
    return;
  }
  // No more events to the page, and the router's pending queries (the
  // page's persistent "events" listener) cancelled with the handler. The
  // router may be used on CEF's UI thread only, which exists only while CEF
  // runs: after CefShutdown, RemoveHandler ends the process with a failed
  // check (mitcad#2394).
  m_bridge->clear();
  if (cef::engineRunning()) {
    m_router->RemoveHandler(m_bridge.get());
  }
  m_router = nullptr;
}

void CefView::closeBrowser() {
  // The bridge first, while the browser can still tell its renderer the
  // queries are cancelled.
  releaseBridge();
  if (m_client) {
    m_client->detach();
  }
  if (m_browser) {
    if (cef::engineRunning()) {
      m_browser->GetHost()->CloseBrowser(true);
    }
    m_browser = nullptr;
  }
  m_client = nullptr;
}

void CefView::load(const QUrl& url) {
  if (!m_browser) {
    m_pending = url;
    return;
  }
  m_browser->GetMainFrame()->LoadURL(url.toString(QUrl::FullyEncoded).toStdString());
}

void CefView::setHtml(const QString& html) {
  load(QUrl(QStringLiteral("data:text/html;charset=utf-8;base64,") +
            QString::fromLatin1(html.toUtf8().toBase64())));
}

void CefView::back() {
  if (m_browser) {
    m_browser->GoBack();
  }
}

void CefView::forward() {
  if (m_browser) {
    m_browser->GoForward();
  }
}

void CefView::reload() {
  if (m_browser) {
    m_browser->Reload();
  }
}

void CefView::runJavaScript(const QString& script) {
  if (m_browser) {
    m_browser->GetMainFrame()->ExecuteJavaScript(script.toStdString(), CefString(browserdiag::kScriptSource), 0);
  }
}

void CefView::clickAt(const QPoint& point) {
  CefRefPtr<CefBrowserHost> browserHost = host();
  if (!browserHost) {
    return;
  }
  // Real input: a click the page takes as the user's own (a site's
  // download after the first one needs a user's gesture).
  CefMouseEvent event = mouseEventAt(QPointF(point), Qt::NoModifier, Qt::NoButton);
  browserHost->SendMouseMoveEvent(event, false);
  event.modifiers = EVENTFLAG_LEFT_MOUSE_BUTTON;
  browserHost->SendMouseClickEvent(event, MBT_LEFT, false, 1);
  event.modifiers = 0;
  browserHost->SendMouseClickEvent(event, MBT_LEFT, true, 1);
}

void CefView::clearBrowsingData() {
  CefRefPtr<CefRequestContext> context = cef::requestContext();
  if (context) {
    if (CefRefPtr<CefCookieManager> cookies = context->GetCookieManager(nullptr)) {
      cookies->DeleteCookies(CefString(), CefString(), nullptr);
    }
    context->ClearHttpAuthCredentials(nullptr);
  }
  if (m_browser) {
    m_browser->GetHost()->ExecuteDevToolsMethod(0, "Network.clearBrowserCache", nullptr);
  }
}

// --- From the client ----------------------------------------------------------

void CefView::browserCreated(CefRefPtr<CefBrowser> browser) {
  m_creating = false;
  m_browser = browser;
  applyScale();
  host()->WasHidden(!isVisible());
  if (hasFocus()) {
    host()->SetFocus(true);
  }
  if (m_pending.isValid()) {
    const QUrl pending = m_pending;
    m_pending = QUrl();
    load(pending);
  }
}

void CefView::browserClosing() {
  m_browser = nullptr;
}

void CefView::painted(bool popup, const void* buffer, int width, int height) {
  if (buffer == nullptr || width <= 0 || height <= 0) {
    return;
  }
  // A page that paints keeps the loop's fast pace (mitcad#5745): its next
  // frame may wait in CEF's delayed work, which CEF does not ask for.
  cef::noteFrame();
  // CEF's BGRA pixels, premultiplied: Qt's ARGB32 on a little-endian machine.
  QImage image(static_cast<const uchar*>(buffer), width, height, width * 4, QImage::Format_ARGB32_Premultiplied);
  QImage copy = image.copy();
  // The scale the frame was painted with (mitcad#1716): CEF is given the
  // view in physical pixels (mitcad#1657), each size with the scale it was
  // given at (viewRect), and a frame is of one of those sizes. It is drawn
  // at that scale from the view's top left: a frame painted before a resize
  // keeps its own scale (never stretched to the view's new size), so frames
  // never alternate between two scales. A popup's is the view's scale (its
  // rectangle came back at it); a frame of a size never asked for, too.
  const ViewRequest* request = popup ? nullptr : requestOf(QSize(width, height));
  const double ratio = request != nullptr ? request->scale : m_scale;
  copy.setDevicePixelRatio(ratio);
  if (!popup) {
    const QSize viewSize = size();
    const QString origin = request != nullptr
                                ? QStringLiteral("painted at scale %1 for %2x%3")
                                      .arg(request->scale, 0, 'f', 2)
                                      .arg(request->logical.width())
                                      .arg(request->logical.height())
                                : QStringLiteral("painted at an unknown scale");
    const QString frame = QStringLiteral("%1x%2 px at scale %3 for a view of %4x%5 at scale %6, %7")
                              .arg(width)
                              .arg(height)
                              .arg(ratio, 0, 'f', 2)
                              .arg(viewSize.width())
                              .arg(viewSize.height())
                              .arg(devicePixelRatioF(), 0, 'f', 2)
                              .arg(origin);
    if (frame != m_frameLogged) {
      m_frameLogged = frame;
      qDebug().noquote() << QStringLiteral("Component browser frame: %1").arg(frame);
    }
  }
  if (popup) {
    m_popup = copy;
    update(m_popupRect);
  } else {
    m_frame = copy;
    update();
  }
}

void CefView::popupShown(bool show) {
  m_popupShown = show;
  if (!show) {
    m_popup = QImage();
    update();
  }
}

void CefView::popupSized(const QRect& rect) { m_popupRect = rect; }

void CefView::imeBoundsChanged(const QRect& caret) {
  m_caret = caret;
  updateMicroFocus();
}

void CefView::pageCommitted() { applyZoom(); }

void CefView::addressChanged(const QString& url) {
  // A page committed (one from the back-forward cache too): its site's zoom.
  applyZoom();
  m_url = QUrl(url);
  emit urlChanged(m_url);
}

void CefView::titleChangedTo(const QString& title) {
  m_title = title;
  emit titleChanged(title);
}

void CefView::loadingChanged(bool /*loading*/, bool canGoBack, bool canGoForward) {
  m_canGoBack = canGoBack;
  m_canGoForward = canGoForward;
  emit navigationChanged();
}

void CefView::loadEnded(bool ok) {
  // How the page draws WebGL, for the feedback diagnostics (mitcad#1906):
  // the probe's answer comes back through the console (logged).
  // Not in a tutorial's page, which has no WebGL (createBrowser).
  const QString scheme = m_url.scheme();
  if (ok && m_bridgeFolder.isEmpty() &&
      (scheme == QLatin1String("http") || scheme == QLatin1String("https") || scheme == QLatin1String("file"))) {
    runJavaScript(QString::fromLatin1(browserdiag::kWebglProbeScript));
  }
  emit loadFinished(ok);
}

void CefView::cursorChanged(int type) { setCursor(QCursor(cursorShape(type))); }

void CefView::logged(bool error, const QString& message, const QString& source, int line) {
  if (message.startsWith(QStringLiteral("mitcad:"))) {
    // MitCad's own scripts' lines only from their source (mitcad#2615): a
    // page's own "mitcad:webgl off" writes no marker; a tutorial's page has
    // no probe.
    const bool ours = source == QLatin1String(browserdiag::kScriptSource);
    if (ours && !m_bridgeFolder.isEmpty() && message.startsWith(QLatin1String(kBridgeCallMarker))) {
      bool number = false;
      const std::uint64_t id = message.mid(static_cast<int>(sizeof(kBridgeCallMarker)) - 1).toULongLong(&number);
      if (number) {
        // From the event loop, never from within CEF (TutorialPageHost).
        QTimer::singleShot(0, this, [this, id] { answerBridgeCalls(id); });
      }
      return;
    }
    if (ours && m_bridgeFolder.isEmpty() && cef::noteScriptMessage(message)) {
      return;
    }
    emit consoleMessage(message, ours);
    return;
  }
  cef::notePageMessage(m_url.toString(), error, message, source, line);
}

void CefView::navigationRefused(const QString& url, bool userGesture) {
  const QUrl address(url);
  if (userGesture && tutorialrules::webLinkAddress(address)) {
    emit webLinkClicked(address);
    return;
  }
  qInfo().noquote() << QStringLiteral("Tutorial page: refused a page outside the tutorial's folder: %1")
                           .arg(tutorialrules::logSafeText(url, 200));
}

QString CefView::downloadStarting(std::uint32_t id, const QString& suggestedName, const QUrl& url) {
  // CEF asks again for a download it resumes on its own: it goes on into
  // the same file rather than a new folder each time (mitcad#1716).
  const QString known = m_downloads.pathOf(id);
  if (!known.isEmpty()) {
    return known;
  }
  const QString path = beforeDownload ? beforeDownload(suggestedName, url) : QString();
  m_downloads.started(id, path);
  return path;
}

void CefView::downloadChanged(std::uint32_t id, qint64 received, qint64 total, DownloadState state,
                              const QString& reportedPath, const QString& reason, const QString& detail) {
  static const char* const kStates[] = {"in progress", "complete", "canceled", "interrupted"};
  const QLatin1String stateName(kStates[static_cast<int>(state)]);
  // Told only while this view's download runs, an end once (mitcad#2281,
  // mitcad#2289): a report after its end, or one of an item this view
  // never started (as a finished download of an earlier run that the
  // profile's history brings back), would import a file that is gone with
  // its folder. Logged as info, not debug: the lines that show the cause
  // of mitcad#2281's "is empty" note in a session log.
  const WebDownloadReports::Verdict verdict = m_downloads.report(id, state, reportedPath);
  switch (verdict.ignored) {
  case WebDownloadReports::Ignored::None:
  case WebDownloadReports::Ignored::Refused: // canceled by the handler before it comes here
    break;
  case WebDownloadReports::Ignored::AfterEnd:
    qInfo().noquote() << QStringLiteral("Component browser download %1: reported again after its end (%2), ignored")
                             .arg(id)
                             .arg(stateName);
    return;
  case WebDownloadReports::Ignored::AfterInterruption:
    qInfo().noquote()
        << QStringLiteral("Component browser download %1: reported again after it was interrupted (%2), ignored")
               .arg(id)
               .arg(stateName);
    return;
  case WebDownloadReports::Ignored::NotStarted:
    // CEF reports a download before it asks where it goes: in progress,
    // with no path yet, for the debug log only.
    if (state == DownloadState::InProgress) {
      qDebug().noquote() << QStringLiteral("Component browser download %1: in progress, %2 of %3 bytes, not started yet")
                                .arg(id)
                                .arg(received)
                                .arg(total);
    } else {
      qInfo().noquote() << QStringLiteral("Component browser download %1: %2, but not started in this window (%3), "
                                          "ignored")
                               .arg(id)
                               .arg(stateName)
                               .arg(QDir::toNativeSeparators(reportedPath));
    }
    return;
  }
  if (!verdict.told()) {
    return;
  }
  const QString& path = verdict.path;
  // Each state, and the progress in tenths, for the log (where a download
  // stops shows there); CEF calls this on its browser thread, which is Qt's
  // main thread (the external message pump).
  const int tenth = total > 0 ? static_cast<int>(received * 10 / total) : (received > 0 ? 1 : 0);
  DownloadLog& logged = m_downloadLog[id];
  if (!logged.seen || logged.state != state || logged.tenth != tenth) {
    logged = DownloadLog{true, state, tenth};
    qDebug().noquote() << QStringLiteral("Component browser download %1: %2, %3 of %4 bytes%5, %6")
                              .arg(id)
                              .arg(stateName)
                              .arg(received)
                              .arg(total)
                              .arg(detail.isEmpty() ? QString() : QStringLiteral(", ") + detail)
                              .arg(QDir::toNativeSeparators(path));
  }
  if (state != DownloadState::InProgress) {
    m_downloadLog.erase(id);
  }
  emit downloadUpdated(id, received, total, static_cast<int>(state), path, reason);
}

// --- Qt's events ----------------------------------------------------------------

void CefView::screenChanged() {
  // A screen change never ends MitCad (mitcad#2125): it comes when the
  // system announces its screens again, as after a graphics driver reset,
  // when the design view's own attach to the graphics card may fail at the
  // same moment; an exception that left here would leave Qt's event
  // handler. The failure is logged once, the browser goes on with the
  // screen it was last told of.
  try {
    qDebug().noquote() << QStringLiteral("Component browser scale: %1").arg(devicePixelRatioF(), 0, 'f', 2);
    // MITCAD_TEST_GL_FAILURE=throw (tests only): the screen change throws
    // here too, as the design view's attach does.
    if (qEnvironmentVariable("MITCAD_TEST_GL_FAILURE") == QLatin1String("throw")) {
      throw std::runtime_error("a screen change that throws (MITCAD_TEST_GL_FAILURE)");
    }
    applyScale(true);
  } catch (const std::exception& failure) {
    screenChangeFailed(QString::fromUtf8(failure.what()));
  } catch (...) {
    screenChangeFailed(QStringLiteral("an exception of an unknown type"));
  }
}

void CefView::screenChangeFailed(const QString& reason) {
  if (m_screenChangeFailureLogged) {
    return;
  }
  m_screenChangeFailureLogged = true;
  qWarning().noquote() << QStringLiteral("Component browser: a screen change failed: %1").arg(logname::text(reason));
}

bool CefView::event(QEvent* event) {
  // Qt sends it when the window's scale changes (another screen, a display
  // setting, Wayland's fractional scale arriving after the window shows):
  // CEF is told, as the API asks, should it paint at the scale.
  if (event->type() == QEvent::DevicePixelRatioChange) {
    screenChanged();
  }
  const bool handled = QWidget::event(event);
  // Input or a change of visibility or size gives CEF work (mitcad#5745):
  // the loop runs at once and keeps its fast pace while CEF answers it.
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonRelease:
  case QEvent::MouseButtonDblClick:
  case QEvent::MouseMove:
  case QEvent::Wheel:
  case QEvent::Leave:
  case QEvent::KeyPress:
  case QEvent::KeyRelease:
  case QEvent::InputMethod:
  case QEvent::FocusIn:
  case QEvent::FocusOut:
  case QEvent::Show:
  case QEvent::Hide:
  case QEvent::Resize:
    if (m_browser) {
      cef::pumpSoon();
    }
    break;
  default:
    break;
  }
  return handled;
}

void CefView::paintEvent(QPaintEvent* event) {
  QPainter painter(this);
  painter.fillRect(event->rect(), palette().color(QPalette::Base));
  if (!m_frame.isNull()) {
    painter.drawImage(QPoint(0, 0), m_frame);
  }
  if (m_popupShown && !m_popup.isNull()) {
    painter.drawImage(m_popupRect.topLeft(), m_popup);
  }
}

void CefView::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  // The size only: the screen is the same (mitcad#1716; a screen's or a
  // scale's change comes through screenChanged). CEF asks for the view's
  // rectangle, kept with its scale for the frames it paints at that size.
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->WasResized();
  }
}

void CefView::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  // The window's screen, which the window has once it shows: another
  // screen may have another scale or size.
  QWindow* screenWindow = window()->windowHandle();
  if (screenWindow != nullptr && screenWindow != m_screenWindow) {
    if (m_screenWindow) {
      disconnect(m_screenWindow, &QWindow::screenChanged, this, &CefView::screenChanged);
    }
    m_screenWindow = screenWindow;
    connect(screenWindow, &QWindow::screenChanged, this, &CefView::screenChanged);
  }
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->WasHidden(false);
    applyScale();
  } else {
    createBrowser();
  }
}

void CefView::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->WasHidden(true);
  }
}

void CefView::sendMouse(QMouseEvent* event, bool up, int clicks) {
  CefRefPtr<CefBrowserHost> browserHost = host();
  if (!browserHost) {
    return;
  }
  cef_mouse_button_type_t button = MBT_LEFT;
  if (event->button() == Qt::RightButton) {
    button = MBT_RIGHT;
  } else if (event->button() == Qt::MiddleButton) {
    button = MBT_MIDDLE;
  } else if (event->button() != Qt::LeftButton) {
    return;
  }
  browserHost->SendMouseClickEvent(mouseEventAt(event->position(), event->modifiers(), event->buttons()), button, up,
                                   clicks);
}

void CefView::mousePressEvent(QMouseEvent* event) {
  setFocus(Qt::MouseFocusReason);
  sendMouse(event, false, 1);
}

void CefView::mouseReleaseEvent(QMouseEvent* event) { sendMouse(event, true, 1); }

void CefView::mouseDoubleClickEvent(QMouseEvent* event) { sendMouse(event, false, 2); }

void CefView::mouseMoveEvent(QMouseEvent* event) {
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->SendMouseMoveEvent(mouseEventAt(event->position(), event->modifiers(), event->buttons()), false);
  }
}

void CefView::leaveEvent(QEvent* event) {
  QWidget::leaveEvent(event);
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->SendMouseMoveEvent(mouseEventAt(mapFromGlobal(QCursor::pos()), Qt::NoModifier, Qt::NoButton), true);
  }
}

void CefView::wheelEvent(QWheelEvent* event) {
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    // In CEF's pixels, so that a notch moves the page as far on the screen
    // at any scale.
    const QPoint delta = event->angleDelta();
    browserHost->SendMouseWheelEvent(mouseEventAt(event->position(), event->modifiers(), event->buttons()),
                                     static_cast<int>(std::lround(delta.x() * m_scale)),
                                     static_cast<int>(std::lround(delta.y() * m_scale)));
    event->accept();
  }
}

void CefView::sendKey(QKeyEvent* event, bool down) {
  CefRefPtr<CefBrowserHost> browserHost = host();
  if (!browserHost) {
    return;
  }
  CefKeyEvent key;
  key.modifiers = modifiersOf(event->modifiers());
  int code = windowsKeyCode(event->key());
#if defined(_WIN32)
  if (code == 0) {
    code = static_cast<int>(event->nativeVirtualKey());
  }
  key.native_key_code = static_cast<int>((event->nativeScanCode() << 16) | 1);
#elif defined(__APPLE__)
  key.native_key_code = static_cast<int>(event->nativeVirtualKey());
#else
  key.native_key_code = static_cast<int>(event->nativeScanCode());
#endif
  key.windows_key_code = code;
  // Commands, system keys and AltGr's characters (mitcad#1840,
  // webbrowser/BrowserKeys.hpp).
  const QString text = event->text();
  const mitcad::BrowserKeyRoles roles = mitcad::browserKeyRoles(event->modifiers(), text, mitcad::currentKeyPlatform());
  key.is_system_key = roles.systemKey ? 1 : 0;
  if (!down) {
    key.type = KEYEVENT_KEYUP;
    browserHost->SendKeyEvent(key);
    return;
  }
  key.type = KEYEVENT_RAWKEYDOWN;
  browserHost->SendKeyEvent(key);
  // The characters typed (not with Control or Command, which are commands;
  // AltGr's with AltGr in place of Control and Alt, so that the page inserts
  // them).
  if (!roles.characters) {
    return;
  }
  for (const QChar c : text) {
    if (c.unicode() < 0x20 && c != QLatin1Char('\r') && c != QLatin1Char('\t')) {
      continue;
    }
    CefKeyEvent character = key;
    character.type = KEYEVENT_CHAR;
    character.windows_key_code = c.unicode();
    character.character = c.unicode();
    character.unmodified_character = c.unicode();
    if (roles.altGr) {
      character.modifiers =
          (character.modifiers & ~static_cast<std::uint32_t>(EVENTFLAG_CONTROL_DOWN | EVENTFLAG_ALT_DOWN)) |
          EVENTFLAG_ALTGR_DOWN;
    }
    browserHost->SendKeyEvent(character);
  }
}

void CefView::keyPressEvent(QKeyEvent* event) {
  // The clipboard through Qt's, which is the same on every platform
  // (Wayland too): Paste types the clipboard's text, the others are the
  // page's own commands.
  if (m_browser) {
    if (event->matches(QKeySequence::Paste)) {
      const QString text = QGuiApplication::clipboard()->text();
      if (!text.isEmpty()) {
        host()->ImeCommitText(text.toStdString(), noRange(), 0);
      }
      event->accept();
      return;
    }
    if (event->matches(QKeySequence::Copy)) {
      m_browser->GetFocusedFrame()->Copy();
      event->accept();
      return;
    }
    if (event->matches(QKeySequence::Cut)) {
      m_browser->GetFocusedFrame()->Cut();
      event->accept();
      return;
    }
    if (event->matches(QKeySequence::SelectAll)) {
      m_browser->GetFocusedFrame()->SelectAll();
      event->accept();
      return;
    }
    if (event->matches(QKeySequence::Undo)) {
      m_browser->GetFocusedFrame()->Undo();
      event->accept();
      return;
    }
    if (event->matches(QKeySequence::Redo)) {
      m_browser->GetFocusedFrame()->Redo();
      event->accept();
      return;
    }
  }
  sendKey(event, true);
  event->accept();
}

void CefView::keyReleaseEvent(QKeyEvent* event) {
  sendKey(event, false);
  event->accept();
}

void CefView::focusInEvent(QFocusEvent* event) {
  QWidget::focusInEvent(event);
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->SetFocus(true);
  }
}

void CefView::focusOutEvent(QFocusEvent* event) {
  QWidget::focusOutEvent(event);
  if (CefRefPtr<CefBrowserHost> browserHost = host()) {
    browserHost->SetFocus(false);
  }
}

bool CefView::focusNextPrevChild(bool) {
  // Tab moves through the page's fields, not out of the view.
  return false;
}

void CefView::inputMethodEvent(QInputMethodEvent* event) {
  CefRefPtr<CefBrowserHost> browserHost = host();
  if (!browserHost) {
    return;
  }
  if (!event->commitString().isEmpty()) {
    browserHost->ImeCommitText(event->commitString().toStdString(), noRange(), 0);
  }
  const QString preedit = event->preeditString();
  if (!preedit.isEmpty()) {
    std::vector<CefCompositionUnderline> underlines;
    CefCompositionUnderline underline;
    underline.range = CefRange(0, static_cast<std::uint32_t>(preedit.size()));
    underline.color = CefColorSetARGB(255, 0, 0, 0);
    underline.background_color = CefColorSetARGB(0, 0, 0, 0);
    underline.thick = 0;
    underlines.push_back(underline);
    int cursor = static_cast<int>(preedit.size());
    for (const QInputMethodEvent::Attribute& attribute : event->attributes()) {
      if (attribute.type == QInputMethodEvent::Cursor) {
        cursor = attribute.start;
      }
    }
    const auto at = static_cast<std::uint32_t>(cursor);
    browserHost->ImeSetComposition(preedit.toStdString(), underlines, noRange(), CefRange(at, at));
  } else if (event->commitString().isEmpty()) {
    browserHost->ImeCancelComposition();
  }
  event->accept();
}

QVariant CefView::inputMethodQuery(Qt::InputMethodQuery query) const {
  if (query == Qt::ImCursorRectangle || query == Qt::ImAnchorRectangle) {
    return m_caret.isValid() ? m_caret : QRect(0, 0, 1, height());
  }
  if (query == Qt::ImEnabled) {
    return true;
  }
  return QWidget::inputMethodQuery(query);
}

} // namespace mitcad
