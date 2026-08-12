import AppKit
import Foundation

let bundleID = "com.openai.codex"
let workspace = NSWorkspace.shared

guard let appURL = workspace.urlForApplication(withBundleIdentifier: bundleID) else {
    print("cannot resolve app URL")
    exit(1)
}
print("resolved: \(appURL.path)\n")

func nowMs(since start: DispatchTime) -> Double {
    Double(DispatchTime.now().uptimeNanoseconds - start.uptimeNanoseconds) / 1_000_000.0
}

func parkOnFinder() {
    if let finder = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first {
        _ = finder.activate(options: [])
    }
    Thread.sleep(forTimeInterval: 0.6)
}

/// Poll until the target owns focus. Returns nil if focus never lands.
func waitForFocus(from start: DispatchTime, budgetMs: Double = 1500) -> Double? {
    while nowMs(since: start) < budgetMs {
        if workspace.frontmostApplication?.bundleIdentifier == bundleID {
            return nowMs(since: start)
        }
        Thread.sleep(forTimeInterval: 0.001)
    }
    return nil
}

print("--- A: NSWorkspace.openApplication (native, handles cooperative yield) ---")
for attempt in 1...3 {
    parkOnFinder()
    let config = NSWorkspace.OpenConfiguration()
    config.activates = true
    let start = DispatchTime.now()
    let semaphore = DispatchSemaphore(value: 0)
    var callbackMs: Double = -1
    workspace.openApplication(at: appURL, configuration: config) { _, _ in
        callbackMs = nowMs(since: start)
        semaphore.signal()
    }
    let returnedMs = nowMs(since: start)
    let focusMs = waitForFocus(from: start)
    _ = semaphore.wait(timeout: .now() + 2)
    print(String(format: "  attempt %d: call returned %6.2f ms | callback %7.1f ms | focus %@",
                 attempt, returnedMs, callbackMs,
                 focusMs.map { String(format: "%7.1f ms", $0) } ?? "NEVER"))
}

print("\n--- B: blocking /usr/bin/open baseline ---")
for attempt in 1...3 {
    parkOnFinder()
    let start = DispatchTime.now()
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    process.arguments = ["-b", bundleID]
    try? process.run()
    process.waitUntilExit()
    let exitedMs = nowMs(since: start)
    let focusMs = waitForFocus(from: start)
    let deltaAfterExit = focusMs.map { $0 - exitedMs }
    print(String(format: "  attempt %d: open exited %7.1f ms | focus %@ | focus lands %@ after exit",
                 attempt, exitedMs,
                 focusMs.map { String(format: "%7.1f ms", $0) } ?? "NEVER",
                 deltaAfterExit.map { String(format: "%+.1f ms", $0) } ?? "n/a"))
}

print("\n--- C: cost of the frontmost fast-path check when already focused ---")
if let target = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first {
    _ = target.activate(options: [])
}
Thread.sleep(forTimeInterval: 0.5)
var checks: [Double] = []
for _ in 0..<1000 {
    let start = DispatchTime.now()
    _ = workspace.frontmostApplication?.bundleIdentifier == bundleID
    checks.append(nowMs(since: start))
}
checks.sort()
print(String(format: "  frontmost check over 1000 calls: median %.4f ms  p99 %.4f ms  max %.4f ms",
             checks[500], checks[990], checks[999]))
