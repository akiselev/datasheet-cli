// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compile claims from a Ferrodoc baseline bundle with the runtime-independent compiler.
use datasheet_compiler::{
    baseline::compile_analog_power_baseline, ferrodoc::adapt_ferrodoc_state,
    quantity::FDX2_REGISTRY_ID,
};
use datasheet_core::{PredicateVocabularySnapshot, ProducerIdentity, Sha256Digest};
use std::{error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let directory = PathBuf::from(args.next().ok_or("expected baseline bundle directory")?);
    let vocabulary: PredicateVocabularySnapshot =
        serde_json::from_slice(&fs::read(args.next().ok_or("expected vocabulary JSON")?)?)?;
    let revision = args.next().ok_or("expected compiler revision")?;
    let mut deltas = vec![fs::read(directory.join("baseline-delta.json"))?];
    for path in args {
        deltas.push(fs::read(path)?);
    }
    let document = adapt_ferrodoc_state(
        &fs::read(directory.join("source.pdf"))?,
        &fs::read(directory.join("document.json"))?,
        &fs::read(directory.join("state.json"))?,
        &deltas.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )?;
    let producer = ProducerIdentity {
        name: "datasheet-compiler".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        code_revision: revision,
        configuration_digest: Sha256Digest::of_bytes(b"ferrodoc-analog-power/1"),
        document_ir_schema: document.schema_version.clone(),
        ontology_snapshot_digest: vocabulary.digest.clone(),
        quantitas_registry_identity: Some(FDX2_REGISTRY_ID.into()),
        model_digest: None,
    };
    let result =
        compile_analog_power_baseline(&document, producer, &vocabulary, Some("analog_power"))?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    Ok(())
}
