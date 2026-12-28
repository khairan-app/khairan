//! `stenofile:` scheme: the files attached to notes (#1095), for the main window only.
//! `stenofile://localhost/<attachment id>` (`http://stenofile.localhost/<id>` on Windows) answers
//! with the file the core stored, read off the main thread and off the database connection; with
//! `?paper`, a photo comes without what it says besides its picture (`ServedFile::read`). Only
//! PNG, JPEG, GIF and WebP (recognised from their content) are served with their type, to be shown
//! in the note; anything else as `application/octet-stream` with `Content-Disposition: attachment`.
//! Every answer carries `X-Content-Type-Options: nosniff` and
//! `Content-Security-Policy: sandbox; default-src 'none'`
//! (`khairan_core::memo_files::ServedFile::headers`): an HTML or SVG file never runs as a page with
//! the app's commands.

use crate::AppState;
use khairan_core::memo_files::ServedFile;
use tauri::http::{Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// Scheme the interface builds an attachment's address with (`convertFileSrc(id, 'stenofile')`).
pub(crate) const SCHEME: &str = "stenofile";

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

/// Handles a request off the main thread: reading the database and the file may wait.
pub(crate) fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    if ctx.webview_label() != "main" {
        responder.respond(empty(StatusCode::FORBIDDEN));
        return;
    }
    let Some(st) = ctx.app_handle().try_state::<AppState>() else {
        responder.respond(empty(StatusCode::SERVICE_UNAVAILABLE));
        return;
    };
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(id) = file_id(&request) else {
            responder.respond(empty(StatusCode::NOT_FOUND));
            return;
        };
        let response = match core.memo_file_served(id).and_then(|file| file.map(|file| holding(&file, &request)).transpose()) {
            Ok(Some(response)) => response,
            Ok(None) => empty(StatusCode::NOT_FOUND),
            Err(e) => {
                tracing::warn!(file = id, "attached file not served: {e:#}");
                empty(StatusCode::INTERNAL_SERVER_ERROR)
            }
        };
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let path = std::env::temp_dir().join(format!("khairan-file-stream-{}", std::process::id()));
        let photo = b"\xFF\xD8\xFF\xE1\0\x14Exif\0\0GPSLatitude!\xFF\xDA\0\x02\x12\xFF\xD9";
        std::fs::write(&path, photo).unwrap();
        let file =
            ServedFile { path: path.clone(), size: photo.len() as u64, content_type: "image/jpeg".into(), disposition: "inline".into() };
        let asked = |uri: &str| {
            let request = Request::builder().uri(uri).body(Vec::new()).unwrap();
            assert_eq!(file_id(&request), Some(12), "{uri}");
            holding(&file, &request).unwrap().into_body()
        };
        assert_eq!(asked("stenofile://localhost/12"), photo);
        for uri in ["stenofile://localhost/12?paper", "http://stenofile.localhost/12?paper"] {
            assert_eq!(asked(uri), b"\xFF\xD8\xFF\xDA\0\x02\x12\xFF\xD9", "{uri}");
        }
        std::fs::remove_file(path).unwrap();
    }
}
