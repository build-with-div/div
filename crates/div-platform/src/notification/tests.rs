//! The notification thread's bookkeeping, over a desktop that only takes
//! notes.

use super::*;

#[derive(Default)]
struct Notes {
    calls: Arc<Mutex<Vec<String>>>,
    next: u32,
}

impl Desktop for Notes {
    type Id = u32;
    type Shown = u32;

    fn request_permission(&mut self) -> NotificationPermission {
        NotificationPermission::Granted
    }

    fn show(
        &mut self,
        key: u64,
        request: &NotificationRequest,
        replaced: Option<&u32>,
    ) -> Result<u32, String> {
        if request.title == "refused" {
            return Err("no".into());
        }
        if request.title == "restarted" {
            self.next = 0;
        }
        self.next += 1;
        self.calls
            .lock()
            .unwrap()
            .push(format!("show {key} for {replaced:?}"));
        Ok(self.next)
    }

    fn close(&mut self, shown: u32) {
        self.calls.lock().unwrap().push(format!("close {shown}"));
    }

    fn id(shown: &u32) -> u32 {
        *shown
    }
}

fn request(title: &str, tag: &str) -> NotificationRequest {
    NotificationRequest {
        title: title.into(),
        tag: tag.into(),
        ..NotificationRequest::default()
    }
}

/// Run `commands`; what the desktop was asked, and what the listener heard.
fn run(commands: Vec<Command<Notes>>) -> (Vec<String>, Vec<(u64, NotificationEvent)>) {
    let (sender, receiver) = mpsc::channel();
    for command in commands {
        sender.send(command).unwrap();
    }
    sender.send(Command::Stop).unwrap();
    let desktop = Notes::default();
    let calls = desktop.calls.clone();
    let heard = Mutex::new(Vec::new());
    work(
        desktop,
        &receiver,
        &Mutex::new(NotificationPermission::Default),
        &|key, event| heard.lock().unwrap().push((key, event)),
    );
    let calls = std::mem::take(&mut *calls.lock().unwrap());
    (calls, heard.into_inner().unwrap())
}

#[test]
fn a_tag_replaces_and_the_old_one_is_not_heard_of_again() {
    use NotificationEvent::{Clicked, Closed, Shown};
    let (calls, heard) = run(vec![
        Command::Show(10, request("a", "")),
        Command::Show(11, request("b", "mail")),
        Command::Show(12, request("c", "")),
        Command::Show(13, request("d", "mail")),
        // The desktop's own numbers: 1, 2, 3 and 4.
        Command::Happened(2, Closed),
        Command::Happened(4, Clicked),
        Command::Happened(4, Closed),
        Command::Happened(4, Clicked),
    ]);
    assert_eq!(
        calls,
        [
            "show 10 for None",
            "show 11 for None",
            "show 12 for None",
            "show 13 for Some(2)"
        ]
    );
    assert_eq!(
        heard,
        [
            (10, Shown),
            (11, Shown),
            (12, Shown),
            (13, Shown),
            (13, Clicked),
            (13, Closed)
        ]
    );
}

#[test]
fn closing_reaches_the_desktop_once_and_is_not_reported() {
    use NotificationEvent::{Closed, Failed, Shown};
    let (calls, heard) = run(vec![
        Command::Show(1, request("a", "")),
        Command::Close(1),
        Command::Close(1),
        Command::Happened(1, Closed),
        Command::Show(2, request("refused", "")),
        Command::Close(2),
    ]);
    assert_eq!(calls, ["show 1 for None", "close 1"]);
    assert_eq!(heard, [(1, Shown), (2, Failed("no".into()))]);
}

#[test]
fn a_refused_replacement_leaves_the_old_one() {
    use NotificationEvent::{Closed, Failed, Shown};
    let (_, heard) = run(vec![
        Command::Show(1, request("a", "t")),
        Command::Show(2, request("refused", "t")),
        Command::Happened(1, Closed),
    ]);
    assert_eq!(heard, [(1, Shown), (2, Failed("no".into())), (1, Closed)]);
}

/// A service that starts again gives the same numbers again.
#[test]
fn a_reused_number_belongs_to_the_new_notification() {
    use NotificationEvent::{Clicked, Closed, Shown};
    let (calls, heard) = run(vec![
        Command::Show(10, request("a", "")),
        Command::Show(11, request("restarted", "")),
        Command::Happened(1, Clicked),
        Command::Close(10),
        Command::Close(11),
    ]);
    assert_eq!(calls, ["show 10 for None", "show 11 for None", "close 1"]);
    assert_eq!(
        heard,
        [(10, Shown), (10, Closed), (11, Shown), (11, Clicked)]
    );
}

#[test]
fn asking_for_permission_answers_and_is_remembered() {
    let (sender, receiver) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    sender.send(Command::RequestPermission(answer)).unwrap();
    sender.send(Command::Stop).unwrap();
    let answered = Mutex::new(NotificationPermission::Default);
    work(Notes::default(), &receiver, &answered, &|_, _| {});
    assert_eq!(answers.recv(), Ok(NotificationPermission::Granted));
    assert_eq!(*answered.lock().unwrap(), NotificationPermission::Granted);
}

#[test]
fn an_icon_is_written_once_and_repaired() {
    let folder =
        std::env::temp_dir().join(format!("div-notification-icons-{}", std::process::id()));
    let icon = NotificationIcon {
        file_name: "a.png".into(),
        bytes: Arc::from(&b"image"[..]),
    };
    let path = icon_file(&folder, &icon).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"image");
    std::fs::write(&path, "cut").unwrap();
    assert_eq!(icon_file(&folder, &icon).unwrap(), path);
    assert_eq!(std::fs::read(&path).unwrap(), b"image");
    let files = std::fs::read_dir(&folder).unwrap().count();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(files, 1);
}

#[test]
fn an_icon_goes_when_nothing_has_used_it_for_long() {
    let folder = std::env::temp_dir().join(format!("div-notification-old-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let named = |letter: &str| format!("{}.png", letter.repeat(64));
    let (old, used, the_apps) = (named("a"), named("b"), named("c"));
    let unfinished = format!("{}.7.part", named("d"));
    let now = SystemTime::now();
    let names = [&old, &used, &the_apps, &unfinished, "holiday.png"];
    for name in names {
        std::fs::write(folder.join(name), "image").unwrap();
        let file = std::fs::File::options()
            .write(true)
            .open(folder.join(name))
            .unwrap();
        file.set_modified(now - 2 * ICON_LIFE).unwrap();
    }
    let icon = NotificationIcon {
        file_name: used.clone(),
        bytes: Arc::from(&b"image"[..]),
    };
    icon_file(&folder, &icon).unwrap();
    delete_old_icons(&folder, Some(&the_apps), now - ICON_LIFE);
    let left: Vec<_> = names
        .into_iter()
        .filter(|name| folder.join(name).exists())
        .collect();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(left, [used.as_str(), the_apps.as_str(), "holiday.png"]);
}

#[test]
#[cfg(target_os = "linux")]
fn a_path_becomes_a_uri() {
    assert_eq!(
        file_uri(Path::new("/home/a b/ü.png")),
        "file:///home/a%20b/%C3%BC.png"
    );
}

#[test]
#[cfg(target_os = "windows")]
fn a_path_becomes_a_uri() {
    for (path, uri) in [
        (r"C:\Users\a b\ü.png", "file:///C:/Users/a%20b/%C3%BC.png"),
        (r"\\?\D:\i.png", "file:///D:/i.png"),
        (r"\\server\share\i.png", "file://server/share/i.png"),
        (r"\\?\UNC\server\share\i.png", "file://server/share/i.png"),
    ] {
        assert_eq!(file_uri(Path::new(path)), uri);
    }
}

#[test]
fn an_app_needs_a_usable_id() {
    let app = NotificationApp {
        id: r"..\other".into(),
        name: "Other".into(),
        icon: None,
    };
    assert!(Notifier::start(app, Arc::new(|_, _| {})).is_err());
}
