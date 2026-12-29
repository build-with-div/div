#![cfg(feature = "http")]

use std::future::Future;
use std::time::Duration;

use div::prelude::*;
use div::{create_resource, http};

fn main() -> Result<(), Error> {
    App::new("dev.example.bulletin")
        .style_preset(StylePreset::BROWSER)
        .window(
            WindowSpec::new("main").title("Bulletin").size(500., 260.),
            || page(fetch),
        )
        .run()
}

async fn fetch() -> Result<String, String> {
    let url = std::env::var("BULLETIN_URL").map_err(|_| "Set BULLETIN_URL to a JSON endpoint.")?;
    let response = http::get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|error| error.to_string())?;
    decode(response.bytes())
}

fn decode(body: &[u8]) -> Result<String, String> {
    let data: serde_json::Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    data["title"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Missing title".to_owned())
}

fn page<F: Future<Output = Result<String, String>> + 'static>(
    load: impl Fn() -> F + 'static,
) -> ViewNode {
    let bulletin = create_resource(|| (), move |_| load());
    let shown = move || {
        if bulletin.loading() {
            return "Loading...".to_owned();
        }
        match bulletin.get() {
            None => "Loading...".to_owned(),
            Some(Err(error)) => format!("Error: {error}"),
            Some(Ok(title)) => title,
        }
    };
    view! {
        <main>
            <p role="status">{shown()}</p>
            <button on:click={move |_| bulletin.refetch()}>"Reload"</button>
        </main>
    }
}

#[test]
fn error_loading_then_success() {
    use div::testing::TestApp;
    use std::cell::Cell;
    let mut app = TestApp::new(LogicalSize::new(500., 260.)).mount(|| {
        let again = Cell::new(false);
        page(move || {
            let retry = again.replace(true);
            async move {
                if retry {
                    div::task::time::sleep(Duration::from_millis(120)).await;
                    decode(br#"{"title":"Meeting at noon"}"#)
                } else {
                    decode(b"{}")
                }
            }
        })
    });
    app.by_text("Error: Missing title");
    app.click(&app.by_text("Reload"));
    app.by_text("Loading...");
    app.find_by_text("Meeting at noon");
    assert!(decode(b"bad json").is_err());
}
