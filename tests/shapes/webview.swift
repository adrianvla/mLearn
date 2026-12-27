// Takes a picture of a page in the system's web view, the one the desktop app uses on macOS.
//   swift tests/shapes/webview.swift <url> <picture.png>
import AppKit
import WebKit

final class Page: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
  let picture: URL
  let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1400, height: 1500), styleMask: [.borderless], backing: .buffered, defer: false)
  let view: WKWebView
  init(url: URL, picture: URL) {
    self.picture = picture
    let configuration = WKWebViewConfiguration()
    // The page says itself when it is drawn.
    configuration.userContentController.addUserScript(WKUserScript(source: """
      const look = () => { if (document.querySelector('[data-testid="letter-shapes-ready"]')) {
        watch.disconnect(); requestAnimationFrame(() => requestAnimationFrame(() => webkit.messageHandlers.ready.postMessage(''))); } };
      const watch = new MutationObserver(look); watch.observe(document, { subtree: true, childList: true }); look();
      """, injectionTime: .atDocumentStart, forMainFrameOnly: true))
    view = WKWebView(frame: window.contentLayoutRect, configuration: configuration)
    super.init()
    configuration.userContentController.add(self, name: "ready")
    view.pageZoom = 1.5
    window.contentView = view
    window.orderBack(nil)
    view.load(URLRequest(url: url))
    DispatchQueue.main.asyncAfter(deadline: .now() + 60) { self.stop("The page was not drawn within a minute") }
  }
  func stop(_ reason: String) { FileHandle.standardError.write(Data((reason + "\n").utf8)); exit(1) }
  func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
    let options = WKSnapshotConfiguration()
    options.snapshotWidth = NSNumber(value: Double(view.bounds.width) * 2 / Double(window.backingScaleFactor))
    view.takeSnapshot(with: options) { image, error in
      guard let image, let data = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: data),
            let png = bitmap.representation(using: .png, properties: [:]) else { return self.stop("No picture: \(String(describing: error))") }
      do { try png.write(to: self.picture) } catch { return self.stop("\(error)") }
      exit(0)
    }
  }
}
let arguments = CommandLine.arguments
guard arguments.count == 3, let url = URL(string: arguments[1]) else { fatalError("Expected a URL and a picture") }
NSApplication.shared.setActivationPolicy(.accessory)
let page = Page(url: url, picture: URL(fileURLWithPath: arguments[2]))
NSApplication.shared.run()
