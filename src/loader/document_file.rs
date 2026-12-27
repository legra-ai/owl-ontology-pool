//! A document's bytes, all of them or up to a limit.

use std::{
    io,
    path::Path,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
};

use tokio::{
    fs::File,
    io::{AsyncRead, ReadBuf},
};

use super::{LoaderError, regular_file::RegularFile};

/// An open document.
pub(crate) type DocumentFile = Limited<File>;

/// A source that fails when a limit is reached before its end.
#[derive(Debug)]
pub(crate) struct Limited<R> {
    inner: R,
    size: u64,
    /// The bytes that may still be read. Counted whatever `size` says: a
    /// file can grow while it is read, and some systems state 0 for files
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
        let metadata = file.metadata().await;
        let size = metadata
            .map_err(|error| LoaderError::io(path, error))?
            .len();
        Ok(Self::new(file, size, limit))
    }
}

impl<R> Limited<R> {
    fn new(inner: R, size: u64, limit: Option<u64>) -> Self {
        Self {
            inner,
            size,
            left: limit,
            stopped: LimitWatch::default(),
        }
    }

    /// The size the document was said to have when it was opened.
    #[cfg_attr(
        not(any(feature = "owl-xml", feature = "rdf-xml", feature = "json-ld")),
        allow(dead_code, reason = "used by codecs disabled in this build")
    )]
    pub(super) fn size(&self) -> u64 {
        self.size
    }

    /// Tells later whether the limit stopped the reading.
    pub(crate) fn watch(&self) -> LimitWatch {
        self.stopped.clone()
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

    use super::Limited;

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

    /// What is read of `bytes`, said to be `size` many, under `limit`: the
    /// bytes handed out, those taken from the source, whether that failed,
    /// and whether by the limit.
    async fn read(bytes: &[u8], size: u64, limit: Option<u64>) -> (Vec<u8>, usize, bool, bool) {
        let source = Counting { bytes, read: 0 };
        let mut limited = Limited::new(source, size, limit);
        let watch = limited.watch();
        let mut out = Vec::new();
        let failed = limited.read_to_end(&mut out).await.is_err();
        (out, limited.inner.read, failed, watch.has_stopped())
    }

    #[tokio::test]
    async fn the_limit_holds_whatever_the_stated_size() {
        let bytes: Vec<u8> = (0..=255).cycle().take(100_000).collect();
        for limit in [0, 1, 8_192, 99_999] {
            let taken = usize::try_from(limit).unwrap();
            // One byte more is taken, to see that the source goes on.
            let expected = (bytes[..taken].to_vec(), taken + 1, true, true);
            for size in [0, 1, 100_000] {
                let read = read(&bytes, size, Some(limit)).await;
                assert!(read == expected, "{limit} of {size}");
            }
        }
    }

    #[tokio::test]
    async fn a_source_within_its_limit_is_read_to_its_end() {
        let bytes = vec![7; 100_000];
        for limit in [None, Some(100_000), Some(u64::MAX)] {
            let expected = (bytes.clone(), 100_000, false, false);
            for size in [0, 1, 100_000, 200_000] {
                let read = read(&bytes, size, limit).await;
                assert!(read == expected, "{limit:?} of {size}");
            }
        }
    }
}
