//! Every registry and pool future is `Send`, so it can run on any executor.

#![cfg(feature = "local-files")]

mod common;

use futures_util::FutureExt;
use owl_ontology_pool::{
    DocumentDigest, InProcessPool, LocalLoader, MemoryBudget, PoolPin, SessionRegistry,
};
use owl_structural_model::{
    DeclarationFacts, DocumentLocation, DocumentSource, DocumentSyntax, ImportIri, OntologyHandle,
    OntologyId, OntologyPin, OntologyPool, OntologyRegistry,
};

fn send<T: Send>(_: &T) {}

#[test]
fn registry_and_pool_futures_are_send() {
    let iri = iri_rfc3987::Iri::parse_owned("http://example.org/a".to_owned()).unwrap();
    let pool = InProcessPool::new(MemoryBudget::mebibytes(1));
    let loader = LocalLoader::reading(common::formats()).build();
    let registry = SessionRegistry::builder(
        pool.clone(),
        LocalLoader::reading(common::formats()).build(),
    )
    .build();
    let root = ImportIri::new(iri.clone());
    let source = DocumentSource::new(
        DocumentLocation::new(iri.clone()),
        DocumentSyntax::Functional,
    );
    let handle = OntologyHandle::new(
        OntologyId::named(iri),
        DocumentDigest::from_bytes([0; 32]),
        source.clone(),
    );
    send(&registry.resolve(&root));
    send(&registry.items(&handle));
    send(&pool.admit(&loader, source));
    let scope = [handle.clone()];
    let declarations = pool.declarations(&loader, &scope);
    send(&declarations);
    send(&registry.declarations(&handle));
    let context = pool
        .declarations(&loader, &[])
        .now_or_never()
        .expect("answered from the stubs")
        .expect("an empty scope");
    send(&pool.items(&loader, &handle, context));
    let pin: PoolPin<DocumentDigest, DeclarationFacts> = pool.pin(&handle);
    let release = pin.release();
    send(&release);
    assert!(
        release
            .now_or_never()
            .is_some_and(|released| released.is_ok())
    );
}
