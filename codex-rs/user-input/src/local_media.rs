//! Reads bounded attachments from the client-facing host.

use std::io;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

use codex_utils_image::MAX_PROMPT_IMAGE_INPUT_BYTES;
use codex_utils_image::PromptImageMode;
use codex_utils_image::data_url_from_bytes;
use codex_utils_image::load_for_prompt_bytes;

use codex_protocol::models::AudioReference;
use codex_protocol::models::ImageDetail;
use codex_protocol::models::ImageReference;
use codex_protocol::models::MAX_PROMPT_AUDIO_INPUT_BYTES;
use codex_protocol::user_input::MAX_ATTACHMENT_DATA_URL_BYTES;
use codex_protocol::user_input::PDF_DATA_URL_PREFIX;
use codex_protocol::user_input::PdfInput;
use codex_protocol::user_input::UserInput;

pub fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

pub fn load_pdf_inputs(paths: &[PathBuf]) -> io::Result<Vec<UserInput>> {
    let mut remaining_bytes = MAX_ATTACHMENT_DATA_URL_BYTES;
    paths
        .iter()
        .map(|path| {
            let pdf = read_local_pdf(path, &mut remaining_bytes).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("Could not attach PDF at {}: {error}", path.display()),
                )
            })?;
            Ok(UserInput::Pdf { pdf })
        })
        .collect()
}

pub fn read_local_pdf(path: &Path, remaining_bytes: &mut usize) -> io::Result<PdfInput> {
    let bytes = read_local_pdf_bytes(path, remaining_bytes)?;
    let file_data = data_url_from_bytes("application/pdf", &bytes);
    let filename = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Ok(PdfInput {
        filename,
        file_data: Some(file_data),
    })
}

/// Reads a PDF and charges its base64-encoded size against the remaining budget.
pub fn read_local_pdf_bytes(path: &Path, remaining_bytes: &mut usize) -> io::Result<Vec<u8>> {
    if !is_pdf_path(path) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a .pdf file",
        ));
    }
    let raw_budget = remaining_bytes.saturating_sub(PDF_DATA_URL_PREFIX.len()) / 4 * 3;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    let bytes = read_bounded_media(file, raw_budget, "PDF")?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing PDF header",
        ));
    }
    *remaining_bytes -= PDF_DATA_URL_PREFIX.len() + bytes.len().div_ceil(3) * 4;
    Ok(bytes)
}

/// Snapshots local image and audio input into portable, validated data URLs.
pub fn snapshot_local_user_input(input: &mut UserInput) -> io::Result<()> {
    match input {
        UserInput::LocalImage { path, detail } => {
            let image_detail = *detail;
            let mode = match image_detail {
                Some(ImageDetail::Original) => PromptImageMode::Original,
                Some(ImageDetail::Auto | ImageDetail::Low | ImageDetail::High) | None => {
                    PromptImageMode::ResizeToFit
                }
            };
            let file_bytes = read_local_image_bytes(path)?;
            let image = load_for_prompt_bytes(path, file_bytes, mode).map_err(io::Error::other)?;
            *input = UserInput::Image {
                image: ImageReference::Inline {
                    image_url: image.into_data_url(),
                },
                detail: image_detail,
            };
        }
        UserInput::LocalAudio { path } => {
            *input = UserInput::Audio {
                audio: AudioReference::Inline {
                    audio_url: read_local_audio_url(path)?,
                },
            };
        }
        _ => {}
    }
    Ok(())
}

/// Reads a bounded client-local audio file into a data URL.
pub(super) fn read_local_audio_url(path: &Path) -> io::Result<String> {
    let mime = audio_mime_for_path(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unsupported audio format"))?;
    let bytes = read_bounded_local_media(path, MAX_PROMPT_AUDIO_INPUT_BYTES, "audio")?;
    Ok(data_url_from_bytes(mime, &bytes))
}

pub(super) fn read_local_image_bytes(path: &Path) -> io::Result<Vec<u8>> {
    read_bounded_local_media(path, MAX_PROMPT_IMAGE_INPUT_BYTES, "image")
}

fn read_bounded_local_media(path: &Path, max_bytes: usize, kind: &str) -> io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    read_bounded_media(file, max_bytes, kind)
}

fn read_bounded_media(file: std::fs::File, max_bytes: usize, kind: &str) -> io::Result<Vec<u8>> {
    if file.metadata()?.len() > max_bytes as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{kind} input exceeds {max_bytes} bytes"),
        ));
    }

    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{kind} input exceeds {max_bytes} bytes"),
        ));
    }
    Ok(bytes)
}

pub fn audio_mime_for_path(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("wav") {
        Some("audio/wav")
    } else if extension.eq_ignore_ascii_case("mp3") {
        Some("audio/mpeg")
    } else if extension.eq_ignore_ascii_case("m4a") {
        Some("audio/mp4")
    } else if extension.eq_ignore_ascii_case("webm") {
        Some("audio/webm")
    } else if extension.eq_ignore_ascii_case("ogg") {
        Some("audio/ogg")
    } else {
        None
    }
}

#[cfg(test)]
#[path = "local_media_tests.rs"]
mod tests;
