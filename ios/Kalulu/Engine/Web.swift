import UIKit
import WebKit

/// La pagina nascosta che fa i codici per gli ascolti: non si vede e non va in rete, ci pensa Rust.
@MainActor
final class HiddenPage: NSObject, WKNavigationDelegate {
    static let shared = HiddenPage()
    private var view: WKWebView?
    private var script = ""
    private var loaded = false
    private var waiting: [String] = []

    func open(_ script: String) {
        close()
        self.script = script
        let rule = #"[{"trigger":{"url-filter":"^(https?|wss?)://"},"action":{"type":"block"}}]"#
        WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "ferma", encodedContentRuleList: rule) { [weak self] list, _ in
            MainActor.assumeIsolated { self?.begin(list) }
        }
    }

    private func begin(_ list: WKContentRuleList?) {
        let setup = WKWebViewConfiguration()
        setup.websiteDataStore = .nonPersistent()
        if let list { setup.userContentController.add(list) }
        let page = WKWebView(frame: CGRect(x: 0, y: 0, width: 1, height: 1), configuration: setup)
        page.customUserAgent = Phone.agent
        page.navigationDelegate = self
        page.isUserInteractionEnabled = false
        page.alpha = 0.01
        page.accessibilityElementsHidden = true
        // Fuori da una finestra iOS le addormenta.
        Phone.top?.view.window?.insertSubview(page, at: 0)
        view = page
        page.loadHTMLString("<!doctype html><html><head></head><body></body></html>", baseURL: URL(string: "https://www.youtube.com"))
    }

    func webView(_ from: WKWebView, didFinish navigation: WKNavigation!) {
        guard from === view, !loaded else { return }
        // Un numero in fondo: iOS si lamenta se il risultato è una funzione.
        from.evaluateJavaScript(script + "\n;0") { [weak self] _, error in
            if let error { print("pagina: \(error)") }
            MainActor.assumeIsolated {
                guard let self, from === self.view else { return }
                self.loaded = true
                let all = self.waiting
                self.waiting = []
                all.forEach(self.run)
            }
        }
    }

    func webViewWebContentProcessDidTerminate(_ from: WKWebView) {
        guard from === view else { return }
        close()
        Bridge.tell("page", #"{"error":"the page closed"}"#)
    }

    func run(_ script: String) {
        guard loaded, let view else { return waiting.append(script) }
        view.evaluateJavaScript(script) { value, error in
            // Le promesse non hanno un valore da dare: come su Android vale quanto un oggetto vuoto.
            if let error, (error as? WKError)?.code != .javaScriptResultTypeIsUnsupported { print("pagina: \(error)") }
            Bridge.tell("page", "{\"value\":" + (value.map(Phone.json) ?? "null") + "}")
        }
    }

    func close() {
        view?.removeFromSuperview()
        (view, loaded, waiting) = (nil, false, [])
    }
}

/// Un sito vero sopra a Kalulu, per accedere o per guardare una pagina. Chiudendolo non resta niente.
@MainActor
final class SitePage: UIViewController, WKNavigationDelegate, WKUIDelegate, UIAdaptivePresentationControllerDelegate {
    /// A questo indirizzo rimanda Discord: nessuno lo apre, si consegna a Rust.
    private static let back = "kalulu-auth"
    private static var open: SitePage?

    private let order: [String: Any]
    private let web: WKWebView
    private let place = UILabel()
    private var watching: NSKeyValueObservation?
    private var looking: Timer?

    private init(_ order: [String: Any]) {
        self.order = order
        let setup = WKWebViewConfiguration()
        setup.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: .zero, configuration: setup)
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    static func open(_ order: [String: Any]) {
        close()
        guard let top = Phone.top else { return Bridge.tell("site", "closed:") }
        let page = SitePage(order)
        open = page
        let frame = UINavigationController(rootViewController: page)
        frame.presentationController?.delegate = page
        // Mentre si scrive una password non la si butta via con un dito.
        frame.isModalInPresentation = true
        top.present(frame, animated: true)
    }

    static func close() {
        guard let old = open else { return }
        open = nil
        old.looking?.invalidate()
        old.watching = nil
        old.web.stopLoading()
        old.navigationController?.dismiss(animated: true)
    }

    private func text(_ key: String) -> String { order[key] as? String ?? "" }
    private var proof: [String] { order["proof"] as? [String] ?? [] }

    override func viewDidLoad() {
        super.viewDidLoad()
        let agent = text("agent")
        web.customUserAgent = agent.isEmpty ? Phone.agent : agent
        web.navigationDelegate = self
        web.uiDelegate = self
        web.allowsBackForwardNavigationGestures = true
        view = web
        // Il nome del sito sempre in vista, per sapere dove si sta scrivendo.
        let title = UILabel()
        title.text = text("title")
        title.font = .preferredFont(forTextStyle: .headline)
        place.font = .preferredFont(forTextStyle: .caption1)
        place.textColor = .secondaryLabel
        let words = UIStackView(arrangedSubviews: [title, place])
        (words.axis, words.alignment) = (.vertical, .center)
        navigationItem.titleView = words
        navigationItem.leftBarButtonItem = key("xmark", text("close")) { Self.close(); Bridge.tell("site", "left:") }
        var keys = [key("arrow.clockwise", text("reload")) { [weak self] in self?.web.reload() }, key("chevron.backward", text("back")) { [weak self] in self?.web.goBack() }]
        if proof.isEmpty, order["returns"] as? Bool != true {
            keys.insert(key("safari", text("outside")) { [weak self] in
                if let url = self?.web.url { UIApplication.shared.open(url) }
                Self.close()
                Bridge.tell("site", "left:")
            }, at: 0)
        }
        navigationItem.rightBarButtonItems = keys
        watching = web.observe(\.url) { [weak self] web, _ in
            MainActor.assumeIsolated {
                guard let self, let url = web.url else { return }
                self.place.text = url.host()
                Bridge.tell("site", "place:" + url.absoluteString)
            }
        }
        if let url = URL(string: text("start")) { web.load(URLRequest(url: url)) }
        if !proof.isEmpty {
            looking = .scheduledTimer(withTimeInterval: 0.7, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.look() } }
        }
    }

    private func key(_ icon: String, _ name: String, _ does: @escaping @MainActor () -> Void) -> UIBarButtonItem {
        let key = UIBarButtonItem(primaryAction: UIAction(title: name, image: UIImage(systemName: icon)) { _ in does() })
        key.accessibilityLabel = name
        return key
    }

    /// Se si è arrivati a casa e c'è il cookie che prova l'accesso, si è entrati.
    private func look() {
        guard Self.open === self, let url = web.url, url.scheme == "https", let host = url.host(), let home = URL(string: text("home"))?.host() else { return }
        guard host == home || host.hasSuffix("." + home) else { return }
        web.configuration.websiteDataStore.httpCookieStore.getAllCookies { [weak self] all in
            MainActor.assumeIsolated {
                guard let self, Self.open === self else { return }
                // Un cookie può valere solo per la pagina dove si è finiti, come y.music.163.com.
                for place in [home, host] {
                    let ours = all.filter { cookie in
                        let domain = cookie.domain.hasPrefix(".") ? String(cookie.domain.dropFirst()) : cookie.domain
                        return place == domain || cookie.domain.hasPrefix(".") && place.hasSuffix("." + domain)
                    }
                    guard ours.contains(where: { self.proof.contains($0.name) && !$0.value.isEmpty }) else { continue }
                    Self.close()
                    Bridge.tell("site", "cookie:" + ours.map { $0.name + "=" + $0.value }.joined(separator: "; "))
                    return
                }
            }
        }
    }

    func webView(_ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url else { return decisionHandler(.cancel) }
        if url.scheme == Self.back {
            Bridge.tell("site", "returned:" + url.absoluteString)
            return decisionHandler(.cancel)
        }
        // Le app che il sito vorrebbe aprire restano chiuse.
        decisionHandler(["https", "http", "about", "blob", "data"].contains(url.scheme) ? .allow : .cancel)
    }

    /// Ciò che vorrebbe una finestra nuova si apre in questa.
    func webView(_ web: WKWebView, createWebViewWith setup: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        web.load(action.request)
        return nil
    }

    func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
        Self.close()
        Bridge.tell("site", "closed:")
    }
}
