def sub(p, a, b):
    t = open(p).read()
    assert t.count(a) == 1, (p, a, t.count(a))
    open(p, 'w').write(t.replace(a, b))

w = 'src/components/workspace/Workspace.tsx'
sub(w, '''    restoredWorksetsRef.current.add(workset.id);

    const activeSub''', '''    restoredWorksetsRef.current.add(workset.id);
    if (dockApi.panels.length === 0) {
      dockApi.addPanel({
        tabComponent: 'workspace', id: String(++nextId.current), component: 'terminal', title: titles.terminal,
        renderer: 'always', params: panelParams('terminal', root, workset),
      });
    }

    const activeSub''')

t = 'src/components/workspace/TerminalTab.tsx'
sub(t, '''    updateRenderer(isRenderedVisible());

    const sessionId''', '''    updateRenderer(isRenderedVisible());

    let benchMode = '';
    const benchStats = { messages: 0, bytes: 0 };
    void invoke<string>('bench_info', { message: `webgl=${Boolean(webglRenderer)}` }).then(mode => {
      benchMode = mode;
      if (mode === 'norender' && terminal.element) terminal.element.style.transform = 'translateX(-100000px)';
    });
    let benchReported = 0;
    window.setInterval(() => {
      if (benchStats.bytes === benchReported) return;
      benchReported = benchStats.bytes;
      void invoke('bench_info', { message: `messages=${benchStats.messages} bytes=${benchStats.bytes} webgl=${Boolean(webglRenderer)}` });
    }, 1000);

    const sessionId''')
sub(t, '''        terminal.write(bytes, () => {
          if''', '''        benchStats.messages += 1;
        benchStats.bytes += bytes.byteLength;
        if (benchMode === 'nowrite') {
          void invoke('pty_ack_output', { sessionId, bytes: bytes.byteLength });
          return;
        }
        terminal.write(bytes, () => {
          if''')

p = 'src-tauri/src/commands/pty.rs'
sub(p, 'const OUTPUT_WINDOW: usize = 256 * 1024;\n', '''const OUTPUT_WINDOW: usize = 256 * 1024;

fn bench_mode() -> String {
    std::env::var("TV1_MODE").unwrap_or_default()
}

fn bench_window() -> usize {
    if bench_mode() == "window1m" {
        1024 * 1024
    } else {
        OUTPUT_WINDOW
    }
}

#[tauri::command]
pub fn bench_info(message: Option<String>) -> String {
    use std::io::Write;
    if let (Some(message), Ok(path)) = (message, std::env::var("TV1_LOG")) {
        if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(log, "{message}");
        }
    }
    bench_mode()
}
''')
t2 = open(p).read()
i = t2.index('impl OutputFlow {')
head, body = t2[:i], t2[i:]
body = body.replace('total + bytes > OUTPUT_WINDOW', 'total + bytes > bench_window()').replace('total + bytes <= OUTPUT_WINDOW =>', 'total + bytes <= bench_window() =>')
assert body.count('bench_window()') == 2
open(p, 'w').write(head + body)
sub(p, '''            if let PtyEvent::Output { data } = &event {
                if !registration''', '''            if matches!(event, PtyEvent::Output { .. }) && bench_mode() == "nosend" {
                return true;
            }
            if let PtyEvent::Output { data } = &event {
                if !registration''')
sub('src-tauri/src/main.rs', '            pty_ack_output,\n', '            pty_ack_output,\n            commands::pty::bench_info,\n')
