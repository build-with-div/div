//! A Div app read and worked through Windows UI Automation, the interface
//! screen readers use.
//!
//! The window is created and never shown, so nothing appears on the screen
//! and no focus moves. The adapter is the one `div-platform` puts on a real
//! window, and the app answers it through `PlatformApplication`, as it
//! answers the event loop.
//!
//! The control types and patterns are the ones Core Accessibility API
//! Mappings 1.2 gives each role for UI Automation, but for `status`: there it
//! is a group, and AccessKit reports a status bar.

#![cfg(all(target_os = "windows", feature = "windows"))]

use accesskit_windows::SubclassingAdapter;
use div::prelude::*;
use div_engine::{AccessibilityActionRequest, AccessibilityTreeUpdate};
use div_platform::PlatformApplication;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Interface};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    TranslateMessage, MSG, PM_REMOVE, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
};

const LIMIT: Duration = Duration::from_secs(60);

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the arguments are the ones Windows called this procedure with.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// A top-level window that is never shown.
fn hidden_window() -> HWND {
    // SAFETY: the class and the window live as long as the test's thread.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap().into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: w!("DivAccessibilityTest"),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!("Div accessibility test"),
            WS_POPUP,
            0,
            0,
            400,
            300,
            None,
            None,
            Some(instance),
            None,
        )
        .unwrap()
    }
}

struct FirstTree(Option<AccessibilityTreeUpdate>);

impl accesskit::ActivationHandler for FirstTree {
    fn request_initial_tree(&mut self) -> Option<AccessibilityTreeUpdate> {
        self.0.take()
    }
}

struct Requests(Sender<AccessibilityActionRequest>);

impl accesskit::ActionHandler for Requests {
    fn do_action(&mut self, request: AccessibilityActionRequest) {
        self.0.send(request).unwrap();
    }
}

/// What a screen reader holds of the app.
struct Client {
    automation: IUIAutomation,
    window: IUIAutomationElement,
}

impl Client {
    fn all(&self) -> Vec<IUIAutomationElement> {
        // SAFETY: calls on live interfaces of this thread's apartment.
        unsafe {
            let all = self.automation.CreateTrueCondition().unwrap();
            let found = self.window.FindAll(TreeScope_Descendants, &all).unwrap();
            (0..found.Length().unwrap())
                .map(|index| found.GetElement(index).unwrap())
                .collect()
        }
    }

    fn list(&self) -> Vec<(UIA_CONTROLTYPE_ID, String)> {
        self.all().iter().map(described).collect()
    }

    fn find(&self, kind: UIA_CONTROLTYPE_ID, name: &str) -> IUIAutomationElement {
        self.all()
            .into_iter()
            .find(|element| described(element) == (kind, name.to_owned()))
            .unwrap_or_else(|| panic!("no {name:?} in {:?}", self.list()))
    }
}

fn described(element: &IUIAutomationElement) -> (UIA_CONTROLTYPE_ID, String) {
    // SAFETY: reads properties of a live element.
    unsafe {
        (
            element.CurrentControlType().unwrap(),
            element.CurrentName().unwrap().to_string(),
        )
    }
}

fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> T {
    // SAFETY: asks a live element for a pattern; `cast` checks its type.
    unsafe { element.GetCurrentPattern(id) }
        .and_then(|pattern| pattern.cast())
        .unwrap_or_else(|error| panic!("{:?} has no such pattern: {error}", described(element)))
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT / 4, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn use_the_app(window: isize) {
    // SAFETY: COM is started for this thread and ended after the last use.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
    {
        // SAFETY: the window lives until this thread is done.
        let client = unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let window = automation
                .ElementFromHandle(HWND(window as *mut _))
                .unwrap();
            Client { automation, window }
        };
        read(&client);
        work(&client);
    }
    // SAFETY: matches the call above.
    unsafe { CoUninitialize() };
}

fn read(client: &Client) {
    let named = |kind, name: &str| (kind, name.to_owned());
    assert_eq!(
        client.list(),
        [
            named(UIA_TextControlTypeId, "Settings"),
            named(UIA_TabControlTypeId, ""),
            named(UIA_TabItemControlTypeId, "General"),
            named(UIA_TabItemControlTypeId, "Privacy"),
            named(UIA_ButtonControlTypeId, "Wi-Fi"),
            named(UIA_SliderControlTypeId, "Volume"),
            named(UIA_EditControlTypeId, "Your name"),
            named(UIA_StatusBarControlTypeId, ""),
            named(UIA_TextControlTypeId, "Ready"),
        ]
    );
    // SAFETY: reads properties of live elements.
    unsafe {
        let heading = client.find(UIA_TextControlTypeId, "Settings");
        assert_eq!(heading.CurrentAriaRole().unwrap().to_string(), "heading");
        let tab = client.find(UIA_TabItemControlTypeId, "General");
        let tab: IUIAutomationSelectionItemPattern = pattern(&tab, UIA_SelectionItemPatternId);
        assert!(tab.CurrentIsSelected().unwrap().as_bool());
        let switch = client.find(UIA_ButtonControlTypeId, "Wi-Fi");
        assert_eq!(switch.CurrentAriaRole().unwrap().to_string(), "switch");
        let switch: IUIAutomationElement6 = switch.cast().unwrap();
        assert_eq!(
            switch.CurrentFullDescription().unwrap().to_string(),
            "Uses data"
        );
        let slider = client.find(UIA_SliderControlTypeId, "Volume");
        let slider: IUIAutomationRangeValuePattern = pattern(&slider, UIA_RangeValuePatternId);
        assert_eq!(slider.CurrentValue().unwrap(), 40.0);
        assert_eq!(slider.CurrentMaximum().unwrap(), 100.0);

        let status = client.find(UIA_StatusBarControlTypeId, "");
        let status: IUIAutomationElement2 = status.cast().unwrap();
        assert_eq!(status.CurrentLiveSetting().unwrap(), Polite);

        let field = client.find(UIA_EditControlTypeId, "Your name");
        let value: IUIAutomationValuePattern = pattern(&field, UIA_ValuePatternId);
        assert_eq!(value.CurrentValue().unwrap().to_string(), "Ada Lovelace");
        // The caret, and the word it stands in.
        let text: IUIAutomationTextPattern = pattern(&field, UIA_TextPatternId);
        let caret = text.GetSelection().unwrap().GetElement(0).unwrap();
        caret.ExpandToEnclosingUnit(TextUnit_Word).unwrap();
        assert_eq!(caret.GetText(-1).unwrap().to_string(), "Lovelace");
    }
}

fn work(client: &Client) {
    // SAFETY: calls on live elements; the app answers on its own thread.
    unsafe {
        let privacy = client.find(UIA_TabItemControlTypeId, "Privacy");
        let privacy: IUIAutomationSelectionItemPattern =
            pattern(&privacy, UIA_SelectionItemPatternId);
        privacy.Select().unwrap();
        wait_for("the tab to be selected", || {
            privacy.CurrentIsSelected().unwrap().as_bool()
        });

        let switch = client.find(UIA_ButtonControlTypeId, "Wi-Fi");
        let switch: IUIAutomationTogglePattern = pattern(&switch, UIA_TogglePatternId);
        assert_eq!(switch.CurrentToggleState().unwrap(), ToggleState_On);
        switch.Toggle().unwrap();
        wait_for("the switch to go off", || {
            switch.CurrentToggleState().unwrap() == ToggleState_Off
        });

        let field = client.find(UIA_EditControlTypeId, "Your name");
        let value: IUIAutomationValuePattern = pattern(&field, UIA_ValuePatternId);
        value.SetValue(&"Grace".into()).unwrap();
        wait_for("the value to change", || {
            value.CurrentValue().unwrap() == "Grace"
        });
        wait_for("the status to follow", || {
            client
                .list()
                .contains(&(UIA_TextControlTypeId, "Hello Grace".to_owned()))
        });
    }
}

fn add(parent: &Element, tag: &str, attributes: &[(&str, &str)], text: &str) -> Element {
    let element = Element::create(&current_document(), tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    if !text.is_empty() {
        element.append_text_node(text).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn settings(body: &Element) {
    add(body, "h1", &[], "Settings");
    let list = add(body, "div", &[("role", "tablist")], "");
    let tab = |name, selected| {
        add(
            &list,
            "button",
            &[("role", "tab"), ("aria-selected", selected)],
            name,
        )
    };
    let tabs = [tab("General", "true"), tab("Privacy", "false")];
    for (index, tab) in tabs.iter().enumerate() {
        let tabs = tabs.clone();
        tab.on("click", move |_| {
            for (other, tab) in tabs.iter().enumerate() {
                let selected = if other == index { "true" } else { "false" };
                tab.set_attribute("aria-selected", selected).unwrap();
            }
        })
        .unwrap();
    }
    let switch = add(
        body,
        "button",
        &[
            ("role", "switch"),
            ("aria-checked", "true"),
            ("aria-label", "Wi-Fi"),
            ("aria-description", "Uses data"),
        ],
        "",
    );
    let toggled = switch.clone();
    switch
        .on("click", move |_| {
            let on = toggled.get_attribute("aria-checked").unwrap().as_deref() == Some("true");
            toggled
                .set_attribute("aria-checked", if on { "false" } else { "true" })
                .unwrap();
        })
        .unwrap();
    add(
        body,
        "div",
        &[
            ("role", "slider"),
            ("tabindex", "0"),
            ("aria-label", "Volume"),
            ("aria-valuenow", "40"),
        ],
        "",
    );
    let field = add(body, "input", &[("aria-label", "Your name")], "");
    field.set_control_value("Ada Lovelace").unwrap();
    field.set_selection(6, 6).unwrap();
    let status = add(body, "div", &[("role", "status")], "Ready");
    let typed = field.clone();
    field
        .on("input", move |_| {
            let name = typed.control_value().unwrap().unwrap();
            status.set_text(&format!("Hello {name}")).unwrap();
        })
        .unwrap();
}

#[test]
fn a_screen_reader_reads_and_works_an_app() {
    let mut app = App::builder().build().unwrap();
    let document = app.document().clone();
    with_document(&document, || settings(&document.body()));
    let window = hidden_window();
    let (sender, requests) = channel();
    let first = app.accessibility_update().unwrap();
    let mut adapter = SubclassingAdapter::new(window, FirstTree(Some(first)), Requests(sender));

    let handle = window.0 as isize;
    let client = std::thread::spawn(move || use_the_app(handle));
    let start = Instant::now();
    while !client.is_finished() && start.elapsed() < LIMIT {
        let mut message = MSG::default();
        // SAFETY: the message loop of the window's own thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        while let Ok(request) = requests.try_recv() {
            app.accessibility_action(request).unwrap();
            let events = adapter.update_if_active(|| app.accessibility_update().unwrap());
            if let Some(events) = events {
                events.raise();
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(client.is_finished(), "the client did not finish");
    client.join().unwrap();
    drop(adapter);
    // SAFETY: this thread made the window.
    unsafe { DestroyWindow(window) }.unwrap();
}
