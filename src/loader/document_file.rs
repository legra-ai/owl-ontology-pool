//! A document's bytes, all of them or up to a limit.

use std::{
    io,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
};

use owl_structural_model::{BytesError, DocumentBytes};
use tokio::{
    fs::File,
    io::{AsyncRead, ReadBuf},
};

use super::{LoaderError, regular_file::RegularFile, stamp::FileStamp};

/// A local file, as the bytes of a document. A format may read it twice; a
/// file that is another one by then is an error, never a mix of two versions.
#[derive(Debug)]
pub struct DocumentFile {
    path: PathBuf,
    /// Opened and not read yet.
    ready: Option<File>,
    stamp: FileStamp,
    limit: Option<u64>,
    stopped: LimitWatch,
}

/// The bytes of one reading of a [`DocumentFile`].
#[derive(Debug)]
pub struct DocumentReader(Limited<File>);

/// A source that fails when a limit is reached before its end.
#[derive(Debug)]
struct Limited<R> {
    inner: R,
    /// The bytes that may still be read. Counted whatever the size of the
    /// file: it can grow while it is read, and some systems state 0 for files
    /// that have content.
    left: Option<u64>,
    stopped: LimitWatch,
}

/// Says after a failure whether the limit was its cause: the codecs wrap the
/// error of their source.
#[derive(Debug, Clone, Default)]
pub(crate) struct LimitWatch(Arc<AtomicBool>);

impl LimitWatch {
    /// Whether the limit stopped the reading.
    pub(crate) fn has_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl DocumentFile {
    /// Open the file at `path`, to read all of it or up to `limit`.
    /// Only a regular file is opened.
    pub(crate) async fn open(path: &Path, limit: Option<u64>) -> Result<Self, LoaderError> {
        let file = RegularFile::open(path).await?;
        let stamp = FileStamp::of_open(&file)
            .await
            .map_err(|error| LoaderError::io(path, error))?;
        Ok(Self {
            path: path.to_path_buf(),
            ready: Some(file),
            stamp,
            limit,
            stopped: LimitWatch::default(),
        })
    }

    /// The size of the file when it was opened.
    pub(super) fn size(&self) -> u64 {
        self.stamp.size()
    }

    /// Tells later whether the limit stopped the reading.
    pub(crate) fn watch(&self) -> LimitWatch {
        self.stopped.clone()
    }

    async fn open_again(&self) -> Result<File, BytesError> {
        let file = match RegularFile::open(&self.path).await {
            Ok(file) => file,
            Err(LoaderError::Io { source, .. }) => return Err(source.into()),
            // Something else is there now.
            Err(_) => return Err(BytesError::Changed),
        };
        if FileStamp::of_open(&file).await? == self.stamp {
            Ok(file)
        } else {
            Err(BytesError::Changed)
        }
    }
}

impl DocumentBytes for DocumentFile {
    type Reader = DocumentReader;

    async fn open(&mut self) -> Result<DocumentReader, BytesError> {
        let file = match self.ready.take() {
            Some(file) => file,
            None => self.open_again().await?,
        };
        Ok(DocumentReader(Limited::new(
            file,
            self.limit,
            self.stopped.clone(),
        )))
    }
}

impl AsyncRead for DocumentReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(context, buffer)
    }
}

impl<R> Limited<R> {
    fn new(inner: R, limit: Option<u64>, stopped: LimitWatch) -> Self {
        Self {
            inner,
            left: limit,
            stopped,
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for Limited<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let Some(left) = self.left else {
            return Pin::new(&mut self.inner).poll_read(context, buffer);
        };
        if left == 0 {
            // Only one more byte tells a source that ends here from one that
            // goes on.
            let mut next = [0];
            let mut next = ReadBuf::new(&mut next);
            if !self.stopped.has_stopped() {
                ready!(Pin::new(&mut self.inner).poll_read(context, &mut next))?;
                if next.filled().is_empty() {
                    return Poll::Ready(Ok(()));
                }
                self.stopped.0.store(true, Ordering::Relaxed);
            }
            return Poll::Ready(Err(io::Error::other("the reading limit is reached")));
        }
        let most = usize::try_from(left).unwrap_or(usize::MAX);
        let wanted = buffer.remaining().min(most);
        let mut part = ReadBuf::new(buffer.initialize_unfilled_to(wanted));
        ready!(Pin::new(&mut self.inner).poll_read(context, &mut part))?;
        let read = part.filled().len();
        buffer.advance(read);
        self.left = Some(left - read as u64);
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io,
        pin::Pin,
        task::{Context, Poll, ready},
    };

    use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

    use super::{LimitWatch, Limited};

    /// Counts the bytes that are read from it.
    struct Counting<'a> {
        bytes: &'a [u8],
        read: usize,
    }

    impl AsyncRead for Counting<'_> {
        fn poll_read(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            buffer: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let before = buffer.filled().len();
            ready!(Pin::new(&mut self.bytes).poll_read(context, buffer))?;
            self.read += buffer.filled().len() - before;
            Poll::Ready(Ok(()))
        }
    }

    /// What is read of `bytes` under `limit`: the bytes handed out, those taken from the source, whether that failed,
    /// and whether by the limit.
    async fn read(bytes: &[u8], limit: Option<u64>) -> (Vec<u8>, usize, bool, bool) {
        let source = Counting { bytes, read: 0 };
        let watch = LimitWatch::default();
        let mut limited = Limited::new(source, limit, watch.clone());
        let mut out = Vec::new();
        let failed = limited.read_to_end(&mut out).await.is_err();
        (out, limited.inner.read, failed, watch.has_stopped())
    }

    #[tokio::test]
    async fn a_source_beyond_its_limit_fails_at_the_limit() {
        let bytes: Vec<u8> = (0..=255).cycle().take(100_000).collect();
        for limit in [0, 1, 8_192, 99_999] {
            let taken = usize::try_from(limit).unwrap();
            // One byte more is taken, to see that the source goes on.
            let expected = (bytes[..taken].to_vec(), taken + 1, true, true);
            assert!(read(&bytes, Some(limit)).await == expected, "{limit}");
        }
    }

    #[tokio::test]
    async fn a_source_within_its_limit_is_read_to_its_end() {
        let bytes = vec![7; 100_000];
        for limit in [None, Some(100_000), Some(u64::MAX)] {
            let expected = (bytes.clone(), 100_000, false, false);
            assert!(read(&bytes, limit).await == expected, "{limit:?}");
        }
    }

    /// A file that is replaced, written or removed between two readings.
    #[tokio::test]
    async fn a_file_that_changed_is_not_read_again() {
        use owl_structural_model::{BytesError, DocumentBytes};
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.omn");
        std::fs::write(&path, "one").unwrap();
        let mut file = super::DocumentFile::open(&path, None).await.unwrap();
        for _ in 0..2 {
            let mut text = String::new();
            let mut reader = file.open().await.unwrap();
            reader.read_to_string(&mut text).await.unwrap();
            assert_eq!(text, "one");
        }
        std::fs::write(&path, "three").unwrap();
        assert!(matches!(file.open().await, Err(BytesError::Changed)));
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(file.open().await, Err(BytesError::Io(_))));
    }
}
