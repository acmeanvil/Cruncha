// SPDX-License-Identifier: GPL-3.0-or-later
// Spike S8 host: a WKWebView (as Tauri's on macOS) showing the bench page from ./www on the
// `cruncha` scheme, with `cruncha-image` requests (and /cells.json, /done) passed to the bench
// server (`bench::serve_renditions`, the app's own rendition handler). Prints what the page
// reports, and the web content and GPU processes' memory (phys_footprint) at each phase mark.
//
//   swiftc -O host.swift -o host && ./host <www dir> [port] [quick]
import Cocoa
import WebKit

let root = URL(fileURLWithPath: CommandLine.arguments[1])
let port = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : "8731"
/// "quick": stop after the first screen of images.
let fragment = CommandLine.arguments.count > 3 ? "#" + CommandLine.arguments[3] : ""

final class Scheme: NSObject, WKURLSchemeHandler {
    var stopped = Set<ObjectIdentifier>()
    func webView(_ w: WKWebView, start task: WKURLSchemeTask) {
        let url = task.request.url!
        let path = url.path
        if url.scheme == "cruncha", path != "/cells.json", path != "/done" {
            let file = root.appendingPathComponent(path == "/" ? "index.html" : String(path.dropFirst()))
            guard let data = try? Data(contentsOf: file) else { task.didFailWithError(NSError(domain: "s8", code: 404)); return }
            let mime = file.pathExtension == "html" ? "text/html" : "text/javascript"
            task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": mime])!)
            task.didReceive(data)
            task.didFinish()
            return
        }
        // cruncha-image://localhost/<doc>/<asset>?… and the server's own paths.
        var c = URLComponents(string: "http://127.0.0.1:\(port)")!
        c.path = path
        c.query = url.query
        let id = ObjectIdentifier(task)
        URLSession.shared.dataTask(with: c.url!) { data, resp, err in
            DispatchQueue.main.async {
                if self.stopped.remove(id) != nil { return }
                guard let data = data, let http = resp as? HTTPURLResponse else {
                    task.didFailWithError(err ?? NSError(domain: "s8", code: 502)); return
                }
                let headers = ["Content-Type": http.value(forHTTPHeaderField: "Content-Type") ?? "application/octet-stream",
                               "Cache-Control": "max-age=31536000, immutable"]
                task.didReceive(HTTPURLResponse(url: url, statusCode: http.statusCode, httpVersion: "HTTP/1.1", headerFields: headers)!)
                task.didReceive(data)
                task.didFinish()
            }
        }.resume()
    }
    func webView(_ w: WKWebView, stop task: WKURLSchemeTask) { stopped.insert(ObjectIdentifier(task)) }
}

func footprintMB(_ pid: pid_t) -> Double {
    guard pid > 0 else { return 0 }
    var info = rusage_info_v2()
    let r = withUnsafeMutablePointer(to: &info) { p in
        p.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V2, $0) }
    }
    return r == 0 ? Double(info.ri_phys_footprint) / 1048576 : 0
}

var web: WKWebView!
var peaks = (web: 0.0, gpu: 0.0)
let started = Date()
func pids() -> (pid_t, pid_t) {
    let w = (web.value(forKey: "_webProcessIdentifier") as? Int32) ?? 0
    let g = (web.responds(to: NSSelectorFromString("_gpuProcessIdentifier")) ? web.value(forKey: "_gpuProcessIdentifier") as? Int32 : nil) ?? 0
    return (w, g)
}
Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in
    guard web != nil else { return }
    let (w, g) = pids()
    peaks.web = max(peaks.web, footprintMB(w))
    peaks.gpu = max(peaks.gpu, footprintMB(g))
}

final class Messages: NSObject, WKScriptMessageHandler {
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        guard let s = m.body as? String else { return }
        if s.hasPrefix("MARK") {
            let (w, g) = pids()
            print(String(format: "%@ @%.1f s: web process %.0f MB now, %.0f MB peak; GPU process %.0f MB now, %.0f MB peak",
                         s, Date().timeIntervalSince(started), footprintMB(w), peaks.web, footprintMB(g), peaks.gpu))
            peaks = (footprintMB(w), footprintMB(g))
        } else {
            print(s)
        }
        fflush(stdout)
        if s.hasPrefix("DONE") { exit(0) }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let cfg = WKWebViewConfiguration()
let scheme = Scheme()
cfg.setURLSchemeHandler(scheme, forURLScheme: "cruncha")
cfg.setURLSchemeHandler(scheme, forURLScheme: "cruncha-image")
cfg.userContentController.add(Messages(), name: "log")
let win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1200, height: 900), styleMask: [.borderless], backing: .buffered, defer: false)
web = WKWebView(frame: win.contentView!.bounds, configuration: cfg)
win.contentView!.addSubview(web)
win.orderFrontRegardless()
print(String(format: "window 1200×900 at %.0fx", win.backingScaleFactor))
web.load(URLRequest(url: URL(string: "cruncha://localhost/index.html\(fragment)")!))
DispatchQueue.main.asyncAfter(deadline: .now() + 900) { print("DONE timeout"); exit(1) }
app.run()
