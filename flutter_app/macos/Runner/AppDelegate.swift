import Cocoa
import FlutterMacOS

@main
class AppDelegate: FlutterAppDelegate {
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    // Toss keeps syncing from the menu bar.
    return false
  }

  override func applicationShouldHandleReopen(
    _ sender: NSApplication, hasVisibleWindows visible: Bool
  ) -> Bool {
    if !visible {
      sender.windows.first { $0 is MainFlutterWindow }?.makeKeyAndOrderFront(self)
    }
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }

  override func applicationDidFinishLaunching(_ notification: Notification) {
    super.applicationDidFinishLaunching(notification)

    // Set up method channel for auto-start
    guard let controller = NSApplication.shared.windows.first?.contentViewController as? FlutterViewController else {
      return
    }

    let autoStartChannel = FlutterMethodChannel(
      name: "toss.app/auto_start",
      binaryMessenger: controller.engine.binaryMessenger
    )

    autoStartChannel.setMethodCallHandler { (call: FlutterMethodCall, result: @escaping FlutterResult) in
      switch call.method {
      case "enableAutoStart":
        let success = AutoStart.setAutoStart(true)
        result(success)
      case "disableAutoStart":
        let success = AutoStart.setAutoStart(false)
        result(success)
      case "isAutoStartEnabled":
        let enabled = AutoStart.isAutoStartEnabled()
        result(enabled)
      default:
        result(FlutterMethodNotImplemented)
      }
    }
  }
}
