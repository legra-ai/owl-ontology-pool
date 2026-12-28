//! Places to look, and a further one behind the local places.

use std::{path::Path, sync::Mutex};

use owl_ontology_pool::{
    FileLocation, LoaderError, LocalLoader, OntologyCandidate, OntologyLocator, ProjectOntologies,
    Substitutions, XmlCatalog,
};
use owl_structural_model::{
    DocumentLocation, DocumentSource, DocumentSyntax, ImportIri, OntologyLoader,
};

use super::{
    common::{Fixture, formats, import, iri},
    ontology, relative,
};

/// Offers the same documents for every IRI, or fails; remembers the questions.
#[derive(Default)]
struct Elsewhere {
    offers: Option<Vec<OntologyCandidate>>,
    asked: Mutex<Vec<ImportIri>>,
}

#[derive(Debug, thiserror::Error)]
#[error("the line is dead")]
struct LineDead;

impl Elsewhere {
    fn offering(sources: impl IntoIterator<Item = DocumentSource>) -> Self {
        Self {
            offers: Some(sources.into_iter().map(OntologyCandidate::new).collect()),
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl OntologyLocator for &Elsewhere {
    type Error = LineDead;

    async fn candidates(&self, ontology: &ImportIri) -> Result<Vec<OntologyCandidate>, LineDead> {
        self.asked.lock().unwrap().push(ontology.clone());
        self.offers.clone().ok_or(LineDead)
    }
}

fn source(path: &Path) -> DocumentSource {
    let location = FileLocation::try_from_path(path).unwrap().location();
    DocumentSource::new(location.unwrap(), DocumentSyntax::Functional)
}

/// What a loader over `folder` and then `elsewhere` finds for `name`.
async fn locate(
    folder: &Path,
    elsewhere: &Elsewhere,
    name: &ImportIri,
) -> Result<Option<DocumentSource>, LoaderError> {
    let builder = LocalLoader::reading(formats()).directory(folder);
    let loader = builder.locator(elsewhere, Substitutions::default()).build();
    loader.locate(name).await
}

#[tokio::test]
async fn a_further_locator_is_asked_only_for_what_no_local_place_knows() {
    let fixture = Fixture::new();
    ontology(&fixture, "project/a.ofn", "a");
    ontology(&fixture, "copies/b.ofn", "b");
    let project = fixture.path().join("project");
    let copy = source(&fixture.path().join("copies/b.ofn"));
    let elsewhere = Elsewhere::offering([copy.clone()]);

    let local = locate(&project, &elsewhere, &import("a")).await.unwrap();
    assert_eq!(local, Some(source(&project.join("a.ofn"))));
    assert_eq!(elsewhere.asked(), 0);

    let found = locate(&project, &elsewhere, &import("b")).await.unwrap();
    assert_eq!(found, Some(copy));
    assert_eq!(*elsewhere.asked.lock().unwrap(), [import("b")]);

    // A path of this computer is not told to another place.
    let file = ImportIri::new(iri_of_file(&project.join("missing.ofn")));
    assert_eq!(locate(&project, &elsewhere, &file).await.unwrap(), None);
    assert_eq!(elsewhere.asked(), 1);
}

fn iri_of_file(path: &Path) -> iri_rfc3987::Iri<String> {
    let location = FileLocation::try_from_path(path).unwrap().location();
    location.unwrap().iri().clone()
}

#[tokio::test]
async fn a_locator_that_fails_or_offers_several_is_an_error() {
    let fixture = Fixture::new();
    ontology(&fixture, "a.ofn", "a");
    let folder = fixture.path();

    let error = locate(folder, &Elsewhere::default(), &import("b")).await;
    let error = error.unwrap_err();
    assert!(
        matches!(&error, LoaderError::Locator { source, .. } if source.is::<LineDead>()),
        "{error}"
    );

    let (one, two) = (folder.join("1.ofn"), folder.join("2.ofn"));
    let elsewhere = Elsewhere::offering([source(&two), source(&one)]);
    match locate(folder, &elsewhere, &import("b")).await.unwrap_err() {
        LoaderError::AmbiguousImport { candidates, .. } => assert_eq!(candidates, [one, two]),
        other => panic!("{other}"),
    }

    let location = DocumentLocation::new(iri("remote.ofn"));
    let remote = DocumentSource::new(location, DocumentSyntax::Functional);
    let error = locate(folder, &Elsewhere::offering([remote]), &import("b")).await;
    assert!(matches!(error, Err(LoaderError::NotAFile(_))));
}

#[tokio::test]
async fn an_answer_that_a_broken_local_file_may_contradict_is_reported() {
    let fixture = Fixture::new();
    let broken = fixture.write("project/broken.ofn", "Ontology(oops");
    ontology(&fixture, "copies/b.ofn", "b");
    let copy = source(&fixture.path().join("copies/b.ofn"));
    let elsewhere = Elsewhere::offering([copy.clone()]);
    let project = ProjectOntologies::within(fixture.path().join("project"), formats());
    let substitutions = Substitutions::default();
    let loader = LocalLoader::reading(formats())
        .project(project.clone())
        .locator(&elsewhere, substitutions.clone())
        .build();

    let found = loader.locate(&import("b")).await.unwrap();
    assert_eq!(found, Some(copy.clone()));
    let made = substitutions.made();
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].import(), made[0].source()), (&import("b"), &copy));
    assert_eq!(made[0].unreadable().collect::<Vec<_>>(), [broken.as_path()]);

    // Mended, the local file is what counts.
    ontology(&fixture, "project/broken.ofn", "b");
    project.refresh().await.unwrap();
    let found = loader.locate(&import("b")).await.unwrap();
    assert_eq!(found, Some(source(&broken)));
    assert!(substitutions.made().is_empty());
}

#[tokio::test]
async fn a_broken_local_file_is_an_error_if_the_further_locator_knows_nothing() {
    let fixture = Fixture::new();
    fixture.write("broken.ofn", "Ontology(oops");
    let error = locate(fixture.path(), &Elsewhere::offering([]), &import("b")).await;
    assert!(matches!(
        error,
        Err(LoaderError::NotFoundAmongUnreadable { .. })
    ));
}

#[tokio::test]
async fn a_project_and_a_catalog_are_locators() {
    let fixture = Fixture::new();
    fixture.functional("1.ofn", "a", Some("a/1"), &[], &[]);
    fixture.functional("2.ofn", "a", Some("a/2"), &[], &[]);
    ontology(&fixture, "b.ofn", "b");
    let project = ProjectOntologies::within(fixture.path(), formats());
    let found = project.candidates(&import("a")).await.unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|it| {
            let file = FileLocation::try_from_location(it.source().location()).unwrap();
            (relative(&fixture, file.path()), it.version_iri().cloned())
        })
        .collect();
    assert_eq!(
        found,
        [
            ("1.ofn".to_owned(), Some(iri("a/1"))),
            ("2.ofn".to_owned(), Some(iri("a/2")))
        ]
    );
    assert!(project.candidates(&import("c")).await.unwrap().is_empty());

    let path = fixture.write(
        "catalog.xml",
        "<catalog><uri name=\"http://example.org/b\" uri=\"b.ofn\"/></catalog>",
    );
    let catalog = XmlCatalog::load(&path).await.unwrap();
    let found = catalog.candidates(&import("b")).await.unwrap();
    assert_eq!(
        found,
        [OntologyCandidate::new(source(
            &fixture.path().join("b.ofn")
        ))]
    );
    assert!(catalog.candidates(&import("a")).await.unwrap().is_empty());

    fixture.write("broken.ofn", "Ontology(oops");
    project.refresh().await.unwrap();
    let error = project.candidates(&import("c")).await.unwrap_err();
    assert!(matches!(error, LoaderError::NotFoundAmongUnreadable { .. }));
}
