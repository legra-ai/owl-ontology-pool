//! One content's stub and its decoded copies.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use owl_structural_model::{OntologyHeader, OntologyId, PassedOver};

use super::{ContextIdentity, decoding::Decoding};

/// The pool's record of one content. The stub (identity, header, the
/// document's declarations `D`, pins) outlives eviction; so do the counters
/// of each decoding.
pub(super) struct Entry<D> {
    id: OntologyId,
    /// The pool's number of this content, in order of first sight.
    serial: u64,
    /// What was recorded at admission; `None` for a content that was only ever
    /// pinned or read by its handle.
    summary: Option<Summary<D>>,
    pins: Arc<AtomicUsize>,
    // bounded: one per distinct declaration context this content was read
    // under (one for context-insensitive syntaxes).
    decodings: HashMap<Option<ContextIdentity>, Decoding>,
}

/// What the loader's summary read of one content.
struct Summary<D> {
    header: OntologyHeader,
    declarations: Arc<D>,
    /// Kept, so that every session that admits the content hears of it.
    passed_over: PassedOver,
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
        self.summary.as_ref().map(|summary| &summary.header)
    }

    /// The document's declarations, once summarized.
    pub(super) fn declarations(&self) -> Option<&Arc<D>> {
        self.summary.as_ref().map(|summary| &summary.declarations)
    }

    /// What was not read of the document; nothing before it is summarized.
    pub(super) fn passed_over(&self) -> PassedOver {
        self.summary
            .as_ref()
            .map_or(PassedOver::NOTHING, |summary| summary.passed_over)
    }

    /// Record what the loader's summary read, and give back the declarations
    /// that an earlier summary of the same content recorded.
    pub(super) fn summarize(
        &mut self,
        header: OntologyHeader,
        declarations: D,
        passed_over: PassedOver,
    ) -> Option<Arc<D>> {
        self.summary
            .replace(Summary {
                header,
                declarations: Arc::new(declarations),
                passed_over,
            })
            .map(|earlier| earlier.declarations)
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
