//! Decode one document fully into pool storage while hashing it.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use owl_structural_model::{
    Axiom, DocumentSource, OntologyHeader, OntologyLoader, RegistryError, RegistryResult,
};

use super::ApproxBytes;
use crate::{DocumentDigest, digest::ContentHasher};

/// One document's decoded content, identity and cost.
pub(super) struct Decoded {
    header: OntologyHeader,
    axioms: Arc<[Axiom]>,
    content: DocumentDigest,
    size: ApproxBytes,
    took: Duration,
}

impl Decoded {
    /// Open `source` through `loader` and pull every axiom into storage.
    pub(super) async fn open<L: OntologyLoader>(
        loader: &L,
        source: &DocumentSource,
    ) -> RegistryResult<Self, L::Error, DocumentDigest> {
        let started = Instant::now();
        let (header, mut stream) = loader
            .open(source)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        let mut hasher = ContentHasher::new(&header);
        // bounded: one ontology's axioms; this is the pool's storage.
        let mut axioms = Vec::new();
        while let Some(axiom) = stream.next().await {
            let axiom = axiom.map_err(RegistryError::Source)?;
            hasher.absorb(&axiom);
            axioms.push(axiom);
        }
        let (content, size) = hasher.finish();
        Ok(Self {
            header,
            axioms: axioms.into(),
            content,
            size,
            took: started.elapsed(),
        })
    }

    pub(super) fn header(&self) -> &OntologyHeader {
        &self.header
    }

    pub(super) fn content(&self) -> DocumentDigest {
        self.content
    }

    pub(super) fn size(&self) -> ApproxBytes {
        self.size
    }

    pub(super) fn took(&self) -> Duration {
        self.took
    }

    pub(super) fn into_parts(self) -> (OntologyHeader, Arc<[Axiom]>) {
        (self.header, self.axioms)
    }
}
