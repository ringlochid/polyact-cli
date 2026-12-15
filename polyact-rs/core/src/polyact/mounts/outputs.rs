//! Only text from actual tool results is exported. A model-provided call ID
//! never becomes a filename. The rest of the process directory stays private.

use std::borrow::Cow;
use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use polyact_protocol::models::FunctionCallOutputBody;
use polyact_protocol::models::ResponseItem;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::super::journal::open_file;
use super::super::journal::prepare_directory;
use super::super::journal::sync_directory;

const MAX_LINES: usize = 2000;
const MAX_BYTES: usize = 50 * 1024;

fn output_directory(dir: &Path, create: bool) -> io::Result<PathBuf> {
    let root = dir.join("outputs");
    prepare_directory(&root, create)?;
    dunce::canonicalize(root)
}

pub(in crate::polyact) fn save_output(
    dir: &Path,
    item: &ResponseItem,
) -> io::Result<Option<String>> {
    let text = match item {
        ResponseItem::FunctionCallOutput { output, .. }
        | ResponseItem::CustomToolCallOutput { output, .. } => match &output.body {
            FunctionCallOutputBody::Text(text) => Cow::Borrowed(text.as_str()),
            FunctionCallOutputBody::ContentItems(_) => {
                let Some(text) = output.body.to_text() else {
                    // An image-only or encrypted result has no recoverable
                    // plain text. Never advertise an empty file for it.
                    return Ok(None);
                };
                Cow::Owned(text)
            }
        },
        ResponseItem::ToolSearchOutput { tools, .. } => {
            Cow::Owned(serde_json::to_string(tools).map_err(io::Error::other)?)
        }
        _ => return Ok(None),
    };
    let root = output_directory(dir, true)?;
    let path = root.join(format!("{}.txt", Uuid::new_v4().simple()));
    let full_path = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Output path is not UTF-8"))?;
    let mut output = super::super::journal::staging::temporary(&root)?;
    output.write_all(text.as_bytes())?;
    output.as_file().sync_all()?;
    output.persist_noclobber(&path).map_err(|err| err.error)?;
    sync_directory(&root)?;
    Ok(Some(full_path.to_owned()))
}

#[derive(Deserialize)]
struct ReadArgs<'a> {
    path: &'a str,
    offset: Option<usize>,
    limit: Option<usize>,
}

pub(in crate::polyact) fn read_output(dir: &Path, args: &Value) -> Result<String, String> {
    let request =
        ReadArgs::deserialize(args).map_err(|err| format!("Invalid read arguments: {err}"))?;
    let offset = request.offset.unwrap_or(1);
    let limit = request.limit.unwrap_or(MAX_LINES).min(MAX_LINES);
    if offset == 0 || limit == 0 {
        return Err("offset and limit must be positive line numbers.".into());
    }
    let root = output_directory(dir, false)
        .map_err(|err| format!("Cannot open process outputs: {err}"))?;
    let supplied = Path::new(request.path);
    let name = supplied
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Expected a saved output path.")?;
    let stem = name
        .strip_suffix(".txt")
        .ok_or("Expected a saved output path.")?;
    if stem.len() != 32 || !stem.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Expected a saved output path.".into());
    }
    // Accept either our full placeholder or its process-relative form. Rebuild
    // the target using the trusted root, never open the user-supplied path.
    let path = root.join(name);
    if supplied != path && supplied != Path::new("outputs").join(name) {
        return Err("Only saved outputs of this process can be read.".into());
    }
    let file =
        open_file(&path, false, false).map_err(|err| format!("Cannot open output: {err}"))?;
    read_lines(BufReader::new(file), offset, limit)
        .map_err(|err| format!("Cannot read output: {err}"))
}

fn read_lines(mut reader: impl BufRead, offset: usize, limit: usize) -> io::Result<String> {
    for _ in 1..offset {
        if reader.skip_until(b'\n')? == 0 {
            break;
        }
    }
    if offset > 1 && reader.fill_buf()?.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "offset is beyond the end of the output",
        ));
    }
    let mut page = Vec::new();
    let mut lines = 0;
    let mut byte_limit = false;
    while lines < limit {
        let previous = page.len();
        // Even a multi-megabyte single line must not allocate past the page.
        let mut bounded = reader.by_ref().take((MAX_BYTES - previous + 1) as u64);
        if bounded.read_until(b'\n', &mut page)? == 0 {
            break;
        }
        if page.len() > MAX_BYTES {
            if lines == 0 {
                return Ok(format!(
                    "[Line {offset} exceeds the 50 KiB read limit. Ask a thread to inspect that line.]"
                ));
            }
            page.truncate(previous);
            byte_limit = true;
            break;
        }
        lines += 1;
    }
    let more = byte_limit || (lines == limit && !reader.fill_buf()?.is_empty());
    let mut result =
        String::from_utf8(page).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    if more {
        result.push_str(&format!("\n[Use offset={} to continue.]", offset + lines));
    }
    Ok(result)
}
