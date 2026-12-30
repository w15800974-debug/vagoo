//! Manual / compositor test: `paste <label> <command that sends Shift+Insert>`.
//! Pastes /tmp/e2e/sample.txt (terminals get a trailing newline) and reports the clipboard.
#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut text = std::fs::read_to_string("/tmp/e2e/sample.txt").expect("sample");
    if args[1] == "vte" {
        text.push('\n');
    }
    vagoo_inject::copy("previous clipboard").expect("copy");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let result = vagoo_inject::insert_with(&text, || {
        let mut command = args[2].split_whitespace();
        let program = command.next().ok_or("no command")?;
        let status = std::process::Command::new(program).args(command).status().map_err(|e| e.to_string())?;
        status.success().then_some(()).ok_or_else(|| "key injection failed".into())
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    let clipboard = arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default();
    let state = if clipboard == "previous clipboard" {
        "restored"
    } else if clipboard == text {
        "dictation kept"
    } else {
        "other"
    };
    println!("{} insert={result:?} clipboard={state}", args[1]);
}

#[cfg(not(target_os = "linux"))]
fn main() {}
