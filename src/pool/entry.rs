//! One content's stub and its decoded copies.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use owl_structural_model::{OntologyHeader, OntologyId};

use super::{ContextIdentity, decoding::Decoding};

/// The pool's record of one content. The stub (identity, header, the
/// document's declarations `D`, pins) outlives eviction; so do the counters
/// of each decoding.
pub(super) struct Entry<D> {
    id: OntologyId,
    /// The pool's number of this content, in order of first sight.
    serial: u64,
    /// The header and declarations recorded at admission; `None` for a
    /// content that was only ever pinned or read by its handle.
    summary: Option<(OntologyHeader, Arc<D>)>,
    pins: Arc<AtomicUsize>,
    // bounded: one per distinct declaration context this content was read
    // under (one for context-insensitive syntaxes).
    decodings: HashMap<Option<ContextIdentity>, Decoding>,
}

impl<D> Entry<D> {
    /// A stub with nothing decoded.
    pub(super) fn stub(id: OntologyId, serial: u64) -> Self {
        Self {
            id,
            serial,
            summary: None,
            pins: Arc::default(),
            decodings: HashMap::new(),
        }
    }

    pub(super) fn id(&self) -> &OntologyId {
        &self.id
    }

    pub(super) fn serial(&self) -> u64 {
        self.serial
    }

    /// The header recorded at admission, once summarized.
    pub(super) fn header(&self) -> Option<&OntologyHeader> {
        self.summary.as_ref().map(|(header, _)| header)
    }

    /// The document's declarations, once summarized.
    pub(super) fn declarations(&self) -> Option<&Arc<D>> {
        self.summary.as_ref().map(|(_, declarations)| declarations)
    }

    /// Record what the loader's summary read.
    pub(super) fn summarize(&mut self, header: OntologyHeader, declarations: D) {
        self.summary = Some((header, Arc::new(declarations)));
    }

    pub(super) fn pins(&self) -> &Arc<AtomicUsize> {
        &self.pins
    }

    pub(super) fn is_pinned(&self) -> bool {
        self.pins.load(Ordering::Acquire) > 0
    }

    /// The decoding under `context`, created empty on first use.
    pub(super) fn decoding(&mut self, context: Option<ContextIdentity>) -> &mut Decoding {
        self.decodings.entry(context).or_default()
    }

    pub(super) fn decoding_mut(
        &mut self,
        context: Option<ContextIdentity>,
    ) -> Option<&mut Decoding> {
        self.decodings.get_mut(&context)
    }

    pub(super) fn decodings(&self) -> impl Iterator<Item = (Option<ContextIdentity>, &Decoding)> {
        self.decodings
            .iter()
            .map(|(context, decoding)| (*context, decoding))
    }

    /// Whether any decoding is resident.
    pub(super) fn is_resident(&self) -> bool {
        self.decodings
            .values()
            .any(|decoding| decoding.items().is_some())
    }
}
