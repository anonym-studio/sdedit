import AppKit
// 指定したプロセスのアプリを前面に出す。隠れたウィンドウは描画が抑えられるため。
if let app = NSRunningApplication(processIdentifier: pid_t(CommandLine.arguments[1])!) {
    app.activate(options: [.activateAllWindows])
}
