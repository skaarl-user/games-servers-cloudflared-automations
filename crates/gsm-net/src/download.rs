use std::{
    io,
    path::{Path, PathBuf},
};

use tokio::io::AsyncWriteExt;

use crate::{Checksum, Error, HttpClient, checksum::Verifier};

/// A file of a publisher, with the data that is necessary to verify it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// The HTTPS address of the file.
    pub url: String,
    /// The checksum that the publisher supplies.
    pub checksum: Checksum,
    /// The size limit. If the publisher supplies the size of the file, use this size.
    pub max_bytes: u64,
}

/// The progress of a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The number of bytes that arrived.
    pub received: u64,
    /// The size that the host reported. Nobody verified this number.
    pub total: Option<u64>,
}

impl HttpClient {
    /// Downloads a file, verifies it, and then puts it at the destination.
    ///
    /// - The function writes the data into a temporary file in the directory of the destination.
    ///   After the check of the checksum, it replaces the destination in one step.
    /// - After a failure, the destination is the same as before. The function deletes the temporary file.
    /// - To stop the download, drop the future. This also deletes the temporary file.
    /// - If the computer stops during a download, a file with a name such as `.download-a1b2c3` stays.
    ///   Use a separate directory for downloads, and delete these files when the software starts.
    ///
    /// Use a private directory that already exists. A game server must not have access to it,
    /// because it could change the file after the check.
    ///
    /// # Errors
    ///
    /// The request failed, the file is too large, the checksum is not correct,
    /// or the software cannot write the file.
    pub async fn download(
        &self,
        file: &Download,
        destination: &Path,
        mut on_progress: impl FnMut(Progress) + Send,
    ) -> Result<(), Error> {
        let file_error = |source: io::Error| Error::File {
            path: PathBuf::from(destination),
            source,
        };
        let mut body = self
            .open(&file.url, file.max_bytes, self.download_time)
            .await?;

        let (output, temporary) = tempfile::Builder::new()
            .prefix(".download-")
            .tempfile_in(directory_of(destination))
            .map_err(file_error)?
            .into_parts();
        let mut output = tokio::fs::File::from_std(output);
        let mut verifier = Verifier::new(file.checksum);
        while let Some(part) = body.next().await? {
            verifier.update(&part);
            output.write_all(&part).await.map_err(file_error)?;
            on_progress(Progress {
                received: body.received,
                total: body.total,
            });
        }
        verifier.finish().map_err(|mismatch| Error::Checksum {
            host: body.host,
            mismatch,
        })?;

        // `flush` reports an error of the last write. `sync_all` does not report it.
        output.flush().await.map_err(file_error)?;
        output.sync_all().await.map_err(file_error)?;
        // Windows cannot always replace the destination while the temporary file is open.
        drop(output.into_std().await);
        temporary
            .persist(destination)
            .map_err(|error| file_error(error.error))
    }
}

fn directory_of(file: &Path) -> &Path {
    match file.parent() {
        Some(directory) if directory != Path::new("") => directory,
        _ => Path::new("."),
    }
}
