//! Decode one document fully into pool storage after verifying its bytes.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use owl_structural_model::{Axiom, OntologyHandle, OntologyLoader, RegistryError, RegistryResult};

use super::{
    ApproxBytes,
    declarations::{ScopeDeclarations, ScopeSignature},
};
use crate::{DocumentDigest, digest::AxiomSizer};

/// One document's decoded axioms, their size, scope and cost.
pub(super) struct Decoded {
    axioms: Arc<[Axiom]>,
    size: ApproxBytes,
    scope: ScopeSignature,
    took: Duration,
}

impl Decoded {
    /// Fingerprint the handle's source and fail with
    /// [`RegistryError::ContentChanged`] before decoding if the bytes are no
    /// longer the stub's; then pull every axiom, decoded under
    /// `declarations`, into storage.
    pub(super) async fn load<L: OntologyLoader>(
        loader: &L,
        handle: &OntologyHandle<DocumentDigest>,
        declarations: ScopeDeclarations,
    ) -> RegistryResult<Self, L::Error, DocumentDigest> {
        let started = Instant::now();
        let source = handle.source();
        let fingerprint = loader
            .fingerprint(source)
            .await
            .map_err(RegistryError::Source)?;
        let found = DocumentDigest::of_source(&fingerprint, source);
        if found != *handle.content() {
            return Err(RegistryError::ContentChanged {
                source_doc: Box::new(source.clone()),
                expected: *handle.content(),
                found,
            });
        }
        let scope = declarations.signature();
        let (_, mut stream) = loader
            .open(source, declarations)
            .await
            .map_err(RegistryError::Source)?
            .into_parts();
        let mut sizer = AxiomSizer::default();
        // bounded: one ontology's axioms; this is the pool's storage.
        let mut axioms = Vec::new();
        while let Some(axiom) = stream.next().await {
            let axiom = axiom.map_err(RegistryError::Source)?;
            sizer.absorb(&axiom);
            axioms.push(axiom);
        }
        Ok(Self {
            axioms: axioms.into(),
            size: sizer.finish(),
            scope,
            took: started.elapsed(),
        })
    }

    pub(super) fn took(&self) -> Duration {
        self.took
    }

    pub(super) fn into_parts(self) -> (Arc<[Axiom]>, ApproxBytes, ScopeSignature) {
        (self.axioms, self.size, self.scope)
    }
}
