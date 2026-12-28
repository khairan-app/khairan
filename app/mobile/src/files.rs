//! `stenofile:` scheme: the files attached to notes, as the desktop app serves them
//! (`app/src-tauri/src/file_stream.rs`).
//! `stenofile://localhost/<attachment id>` (`http://stenofile.localhost/<id>` on Android) answers
//! with the file the core stored, read off the main thread and off the database connection; with
//! `?paper`, a photo comes without what it says besides its picture (`ServedFile::read`). Only
//! PNG, JPEG, GIF and WebP (recognised from their content) are served with their type, to be shown
//! in the note; anything else as `application/octet-stream` with `Content-Disposition: attachment`.
//! Every answer carries `X-Content-Type-Options: nosniff` and
//! `Content-Security-Policy: sandbox; default-src 'none'`
//! (`khairan_core::memo_files::ServedFile::headers`): an HTML or SVG file never runs as a page with
//! the app's commands.

use crate::started::Started;
use khairan_core::core::Core;
use khairan_core::memo_files::ServedFile;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// Scheme the interface builds an attachment's address with (`convertFileSrc(id, 'stenofile')`).
pub const SCHEME: &str = "stenofile";

/// Scheme of a meeting's sound, as on the computer (`app/src-tauri/src/audio_stream.rs`):
/// `stenoaudio://localhost/<meeting id>` answers the player's range requests from the file the core gives it.
pub const SOUND_SCHEME: &str = "stenoaudio";

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(status).body(Vec::new()).unwrap_or_default()
}

/// Attachment id of a `stenofile://localhost/<id>` (or `http://stenofile.localhost/<id>`) address:
/// a positive decimal number, nothing else.
fn file_id(request: &Request<Vec<u8>>) -> Option<i64> {
    let id = request.uri().path().trim_start_matches('/');
    let ok = !id.is_empty() && id.len() <= 19 && !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit());
    if ok { id.parse().ok() } else { None }
}

/// Meeting id of a `stenoaudio://localhost/<id>` (or `http://stenoaudio.localhost/<id>`) address.
fn meeting_id(request: &Request<Vec<u8>>) -> Option<&str> {
    let id = request.uri().path().trim_start_matches('/');
    let ok = !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then_some(id)
}

/// Handles a request for a sound off the main thread.
pub fn handle_sound<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let started = ctx.app_handle().state::<Started>().inner().clone();
    tauri::async_runtime::spawn(async move {
        match started.core().await {
            Ok(core) => drop(tauri::async_runtime::spawn_blocking(move || responder.respond(sound(&core, &request)))),
            Err(_) => responder.respond(empty(StatusCode::SERVICE_UNAVAILABLE)),
        }
    });
}

fn sound(core: &Core, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Some(id) = meeting_id(request) else { return empty(StatusCode::NOT_FOUND) };
    // Never the whole of a long one at once: the player asks for the rest.
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).unwrap_or("bytes=0-");
    match core.meeting_audio_chunk(id, Some(range)) {
        Ok(Some(piece)) => {
            let mut b = Response::builder()
                .status(piece.status)
                .header(header::CONTENT_TYPE, piece.mime.as_str())
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CACHE_CONTROL, "no-store");
            if let Some(range) = piece.content_range() {
                b = b.header(header::CONTENT_RANGE, range);
            }
            b.body(piece.body).unwrap_or_default()
        }
        Ok(None) => empty(StatusCode::NOT_FOUND),
        Err(e) => {
            tracing::warn!(meeting = id, "sound not served: {e:#}");
            empty(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

/// The app's own page: `tauri://localhost` on iPhone, `http(s)://tauri.localhost` on Android.
fn own_origin(origin: &[u8]) -> bool {
    matches!(origin, b"tauri://localhost" | b"http://tauri.localhost" | b"https://tauri.localhost")
}

/// Handles a request off the main thread: reading the database and the file may wait.
pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let started = ctx.app_handle().state::<Started>().inner().clone();
    tauri::async_runtime::spawn(async move {
        match started.core().await {
            Ok(core) => drop(tauri::async_runtime::spawn_blocking(move || answer(&core, &request, responder))),
            Err(_) => responder.respond(empty(StatusCode::SERVICE_UNAVAILABLE)),
        }
    });
}

/// The answer that holds an attached file, as the request asks for it (`…/<id>?paper`: for paper).
fn holding(file: &ServedFile, request: &Request<Vec<u8>>) -> anyhow::Result<Response<Vec<u8>>> {
    let body = file.read(request.uri().query())?;
    let mut b = Response::builder().status(StatusCode::OK);
    for (name, value) in file.headers() {
        // The length is the body's, as read.
        if name != "content-length" {
            b = b.header(name, value);
        }
    }
    Ok(b.body(body).unwrap_or_default())
}

fn answer(core: &Core, request: &Request<Vec<u8>>, responder: UriSchemeResponder) {
    let Some(id) = file_id(request) else {
        responder.respond(empty(StatusCode::NOT_FOUND));
        return;
    };
    // The page reads an image it shares or shrinks for a list: its own origin only.
    let origin = request.headers().get("origin").filter(|o| own_origin(o.as_bytes())).cloned();
    let response = match core.memo_file_served(id).and_then(|file| file.map(|file| holding(&file, request)).transpose()) {
        Ok(Some(mut response)) => {
            if let Some(origin) = origin {
                response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            }
            response
        }
        Ok(None) => empty(StatusCode::NOT_FOUND),
        Err(e) => {
            tracing::warn!(file = id, "attached file not served: {e:#}");
            empty(StatusCode::INTERNAL_SERVER_ERROR)
        }
    };
    responder.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_page_reads_a_file() {
        assert!(own_origin(b"tauri://localhost") && own_origin(b"http://tauri.localhost"));
        for other in ["null", "https://example.com", "http://tauri.localhost.example.com", "stenofile://localhost"] {
            assert!(!own_origin(other.as_bytes()), "{other}");
        }
    }

    #[test]
    fn only_a_meeting_id_names_a_sound() {
        let id = |uri: &str| meeting_id(&Request::builder().uri(uri).body(Vec::new()).unwrap()).map(ToString::to_string);
        assert_eq!(id("stenoaudio://localhost/2026-11-26-atelier"), Some("2026-11-26-atelier".into()));
        for bad in ["stenoaudio://localhost/", "stenoaudio://localhost/../khairan.db", "stenoaudio://localhost/a/b"] {
            assert_eq!(id(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_an_attachment_id_is_read_from_the_address() {
        let id = |uri: &str| file_id(&Request::builder().uri(uri).body(Vec::new()).unwrap());
        assert_eq!(id("stenofile://localhost/12"), Some(12));
        assert_eq!(id("http://stenofile.localhost/7"), Some(7));
        for bad in [
            "stenofile://localhost/",
            "stenofile://localhost/0",
            "stenofile://localhost/012",
            "stenofile://localhost/-1",
            "stenofile://localhost/1/2",
            "stenofile://localhost/../khairan.db",
            "stenofile://localhost/99999999999999999999",
        ] {
            assert_eq!(id(bad), None, "{bad}");
        }
    }

    /// What makes a PDF copies a photo as it is into it: the page asks for one that does not say where it was taken.
    #[test]
    fn a_photo_asked_for_paper_says_nothing_of_the_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stored");
        let photo = b"\xFF\xD8\xFF\xE1\0\x14Exif\0\0GPSLatitude!\xFF\xDA\0\x02\x12\xFF\xD9";
        std::fs::write(&path, photo).unwrap();
        let file = ServedFile { path, size: photo.len() as u64, content_type: "image/jpeg".into(), disposition: "inline".into() };
        let asked = |uri: &str| {
            let request = Request::builder().uri(uri).body(Vec::new()).unwrap();
            assert_eq!(file_id(&request), Some(12), "{uri}");
            holding(&file, &request).unwrap().into_body()
        };
        assert_eq!(asked("stenofile://localhost/12"), photo);
        for uri in ["stenofile://localhost/12?paper", "http://stenofile.localhost/12?paper"] {
            assert_eq!(asked(uri), b"\xFF\xD8\xFF\xDA\0\x02\x12\xFF\xD9", "{uri}");
        }
    }
}
