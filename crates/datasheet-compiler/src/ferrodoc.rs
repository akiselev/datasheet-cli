// SPDX-License-Identifier: MIT OR Apache-2.0
//! Portable bridge for the landed Ferrodoc FP0/FDX0 JSON contracts.
//!
//! These wire types deliberately mirror only the public evidence/state fields consumed by
//! Datasheet. The runtime-independent Ferrodoc IR owns identity and state replay.

use std::collections::{BTreeMap, BTreeSet};

use datasheet_core::{
    GeometryQuality, PredicateVocabularySnapshot, ProducerIdentity, Sha256Digest, SourceGeometry,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::baseline::{
    BaselineError, DeterministicBaseline, Fdx2Cell, Fdx2Document, Fdx2Footnote, Fdx2Page,
    Fdx2Table, Fdx2TextEvidence, compile_analog_power_baseline, infer_regime,
};

pub const FERRODOC_EVIDENCE_DELTA_SCHEMA: &str = "ferrodoc-evidence-delta/1";
pub const FERRODOC_DOCUMENT_STATE_SCHEMA: &str = "ferrodoc-document-state/1";
pub const FERRODOC_CONFORMANCE_REVISION: &str = "2a4d886703753a8893bfa17ade8a554df61f59ab";
pub const FERRODOC_EVIDENCE_DELTA_SCHEMA_SHA256: &str =
    "ab98db6810db12bdf22b04e6b113bbbe4cbe43aa187702967ad1db30c1e0ff16";
pub const FERRODOC_DOCUMENT_STATE_SCHEMA_SHA256: &str =
    "a9a81cd6b65acf1a256529337c985ad512d34a7b79274f48a926490c35f1aa2b";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocSchemaVersion {
    pub major: u16,
    pub minor: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocDeltaProducer {
    pub name: String,
    pub version: String,
    pub build: String,
    pub model_digest: Option<String>,
    pub configuration_digest: String,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocPageRegionRef {
    pub page_id: String,
    pub region_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FerrodocRefinementScope {
    Document,
    Pages {
        page_ids: BTreeSet<String>,
    },
    Regions {
        regions: BTreeSet<FerrodocPageRegionRef>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub space: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocPageRect {
    pub page_index: u32,
    pub rect: FerrodocRect,
    pub source_transform: [f64; 6],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocProvenance {
    pub schema_version: FerrodocSchemaVersion,
    pub input_digest: String,
    pub engine_id: String,
    pub engine_version: String,
    pub model_digest: Option<String>,
    pub parameters: BTreeMap<String, serde_json::Value>,
    pub stage: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocSourceLayer {
    pub id: String,
    pub kind: serde_json::Value,
    pub provenance: FerrodocProvenance,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocTextSourceSpan {
    pub evidence_id: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocTableCell {
    pub row: u32,
    pub column: u32,
    pub row_span: u32,
    pub column_span: u32,
    pub text: String,
    #[serde(default)]
    pub geometry: Option<FerrodocPageRect>,
    #[serde(default)]
    pub geometry_quality: FerrodocGeometryQuality,
    #[serde(default)]
    pub source_spans: Vec<FerrodocTextSourceSpan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FerrodocEvidenceContent {
    Text {
        text: String,
    },
    Table {
        rows: u32,
        columns: u32,
        cells: Vec<FerrodocTableCell>,
    },
    Formula {
        latex: String,
    },
    Image {
        artifact: String,
        alt: Option<String>,
    },
    Unknown {
        media_type: String,
        value: serde_json::Value,
    },
}

#[derive(
    Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FerrodocGeometryQuality {
    Glyph,
    Word,
    Line,
    Region,
    PageOnly,
    #[default]
    Unknown,
}

impl From<FerrodocGeometryQuality> for GeometryQuality {
    fn from(value: FerrodocGeometryQuality) -> Self {
        match value {
            FerrodocGeometryQuality::Glyph => Self::ExactGlyph,
            FerrodocGeometryQuality::Word => Self::ExactWord,
            FerrodocGeometryQuality::Line => Self::ExactLine,
            FerrodocGeometryQuality::Region => Self::ExactRegion,
            FerrodocGeometryQuality::PageOnly => Self::PageOnly,
            FerrodocGeometryQuality::Unknown => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocEvidence {
    pub id: String,
    pub layer_id: String,
    pub content: FerrodocEvidenceContent,
    pub geometry: Option<FerrodocPageRect>,
    #[serde(default)]
    pub geometry_quality: FerrodocGeometryQuality,
    pub confidence: Option<f64>,
    pub provenance: FerrodocProvenance,
    #[serde(default)]
    pub engine_metadata: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocSelectedView {
    pub evidence_ids: Vec<String>,
    pub reason: String,
    pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocRegion {
    pub id: String,
    pub kind: String,
    pub geometry: FerrodocPageRect,
    #[serde(default)]
    pub evidence: Vec<FerrodocEvidence>,
    pub selected: Option<FerrodocSelectedView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocPage {
    pub id: String,
    pub index: u32,
    pub bounds: FerrodocPageRect,
    #[serde(default)]
    pub layers: Vec<FerrodocSourceLayer>,
    #[serde(default)]
    pub artifacts: Vec<serde_json::Value>,
    #[serde(default)]
    pub regions: Vec<FerrodocRegion>,
    #[serde(default)]
    pub reading_order: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocEvidenceDelta {
    pub delta_schema: String,
    pub source_pdf_sha256: String,
    pub ir_schema: FerrodocSchemaVersion,
    pub stage: String,
    pub producer: FerrodocDeltaProducer,
    pub scope: FerrodocRefinementScope,
    pub input_state_id: Option<String>,
    #[serde(default)]
    pub required_evidence_ids: BTreeSet<String>,
    #[serde(default)]
    pub new_pages: Vec<FerrodocPage>,
    #[serde(default)]
    pub page_additions: Vec<serde_json::Value>,
    #[serde(default)]
    pub selection_hints: Vec<serde_json::Value>,
    #[serde(default)]
    pub diagnostics: Vec<serde_json::Value>,
    #[serde(default)]
    pub coverage_delta: Vec<serde_json::Value>,
}

impl FerrodocEvidenceDelta {
    pub fn logical_id(&self) -> Result<String, FerrodocBridgeError> {
        self.validate()?;
        let delta: ferrodoc_ir::EvidenceDelta =
            serde_json::from_value(serde_json::to_value(self)?)?;
        Ok(delta.id().map_err(ir_error)?.to_string())
    }

    fn validate(&self) -> Result<(), FerrodocBridgeError> {
        if self.delta_schema != FERRODOC_EVIDENCE_DELTA_SCHEMA || self.ir_schema.major != 1 {
            return Err(FerrodocBridgeError::UnsupportedSchema);
        }
        validate_digest(&self.source_pdf_sha256)?;
        validate_digest(&self.producer.build)?;
        validate_digest(&self.producer.configuration_digest)?;
        if self.producer.name.trim().is_empty() || self.producer.version.trim().is_empty() {
            return Err(FerrodocBridgeError::InvalidDelta("empty producer".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocMaterializedCheckpoint {
    pub document_ir_logical_sha256: String,
    pub artifact_id: String,
    pub representation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocDocumentStateManifest {
    pub state_schema: String,
    pub source_pdf_sha256: String,
    pub ir_schema: FerrodocSchemaVersion,
    pub evidence_delta_ids: BTreeSet<String>,
    pub reconciliation_policy_id: String,
    #[serde(default)]
    pub coverage: Vec<serde_json::Value>,
    pub materialized_ir_checkpoint: Option<FerrodocMaterializedCheckpoint>,
    #[serde(default)]
    pub parent_state_ids: BTreeSet<String>,
}

impl FerrodocDocumentStateManifest {
    pub fn logical_id(&self) -> Result<String, FerrodocBridgeError> {
        if self.state_schema != FERRODOC_DOCUMENT_STATE_SCHEMA || self.ir_schema.major != 1 {
            return Err(FerrodocBridgeError::UnsupportedSchema);
        }
        validate_digest(&self.source_pdf_sha256)?;
        validate_digest(&self.reconciliation_policy_id)?;
        for delta_id in &self.evidence_delta_ids {
            validate_stable_id("delta", delta_id)?;
        }
        for parent_id in &self.parent_state_ids {
            validate_stable_id("state", parent_id)?;
        }
        if let Some(checkpoint) = &self.materialized_ir_checkpoint {
            validate_digest(&checkpoint.document_ir_logical_sha256)?;
            validate_stable_id("artifact", &checkpoint.artifact_id)?;
            if checkpoint.representation.trim().is_empty() {
                return Err(FerrodocBridgeError::WrongState);
            }
        }
        let state: ferrodoc_ir::DocumentStateManifest =
            serde_json::from_value(serde_json::to_value(self)?)?;
        Ok(state.id().map_err(ir_error)?.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FerrodocRegionRefinementTarget {
    pub base_document_state_id: String,
    pub page_id: String,
    pub region_id: String,
    pub requested_capabilities: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FerrodocConformanceInput {
    pub upstream_revision: String,
    pub evidence_delta_schema_sha256: String,
    pub document_state_schema_sha256: String,
    pub evidence_delta: FerrodocEvidenceDelta,
    pub document_state_manifest: FerrodocDocumentStateManifest,
    pub targets: Vec<FerrodocRegionRefinementTarget>,
}

impl FerrodocConformanceInput {
    pub fn validate(&self) -> Result<String, FerrodocBridgeError> {
        if self.upstream_revision != FERRODOC_CONFORMANCE_REVISION
            || self.evidence_delta_schema_sha256 != FERRODOC_EVIDENCE_DELTA_SCHEMA_SHA256
            || self.document_state_schema_sha256 != FERRODOC_DOCUMENT_STATE_SCHEMA_SHA256
        {
            return Err(FerrodocBridgeError::ContractLockMismatch);
        }
        let delta_id = self.evidence_delta.logical_id()?;
        let state_id = self.document_state_manifest.logical_id()?;
        if self.evidence_delta.input_state_id.is_some()
            || !self.evidence_delta.page_additions.is_empty()
            || !matches!(self.evidence_delta.scope, FerrodocRefinementScope::Document)
        {
            return Err(FerrodocBridgeError::UnresolvedInputStatePrecondition);
        }
        if self.evidence_delta.source_pdf_sha256 != self.document_state_manifest.source_pdf_sha256
            || self.evidence_delta.ir_schema != self.document_state_manifest.ir_schema
            || self.document_state_manifest.evidence_delta_ids != BTreeSet::from([delta_id])
        {
            return Err(FerrodocBridgeError::WrongState);
        }
        validate_pages(&self.evidence_delta)?;
        for target in &self.targets {
            self.validate_target(target, &state_id)?;
        }
        Ok(state_id)
    }

    pub fn validate_target(
        &self,
        target: &FerrodocRegionRefinementTarget,
        state_id: &str,
    ) -> Result<(), FerrodocBridgeError> {
        if target.base_document_state_id != state_id
            || target.requested_capabilities.is_empty()
            || target
                .requested_capabilities
                .iter()
                .any(|capability| capability.trim().is_empty())
        {
            return Err(FerrodocBridgeError::StaleTarget);
        }
        validate_stable_id("state", &target.base_document_state_id)?;
        validate_stable_id("page", &target.page_id)?;
        validate_stable_id("region", &target.region_id)?;
        let page = self
            .evidence_delta
            .new_pages
            .iter()
            .find(|page| page.id == target.page_id)
            .ok_or(FerrodocBridgeError::WrongPageQualifiedTarget)?;
        if !page
            .regions
            .iter()
            .any(|region| region.id == target.region_id)
        {
            return Err(FerrodocBridgeError::WrongPageQualifiedTarget);
        }
        Ok(())
    }
}

pub fn adapt_ferrodoc_document(
    input: &FerrodocConformanceInput,
) -> Result<Fdx2Document, FerrodocBridgeError> {
    let state_id = input.validate()?;
    let checkpoint = input
        .document_state_manifest
        .materialized_ir_checkpoint
        .as_ref()
        .map(|checkpoint| Sha256Digest(checkpoint.document_ir_logical_sha256.clone()));
    let schema = input.evidence_delta.ir_schema;
    Ok(Fdx2Document {
        schema_version: format!("ferrodoc-document-ir/{}.{}", schema.major, schema.minor),
        source_pdf_sha256: Sha256Digest(input.evidence_delta.source_pdf_sha256.clone()),
        document_state_id: state_id,
        document_ir_logical_sha256: checkpoint,
        pages: input
            .evidence_delta
            .new_pages
            .iter()
            .map(|page| project_page(page, None))
            .collect::<Result<_, _>>()?,
    })
}

/// Verifies producer bytes and replays the complete ordered delta history before mapping anchors.
/// The portable conformance fixture has a separate entry point because its PDF is synthetic.
pub fn adapt_ferrodoc_state(
    source_pdf: &[u8],
    checkpoint_json: &[u8],
    manifest_json: &[u8],
    delta_json: &[&[u8]],
) -> Result<Fdx2Document, FerrodocBridgeError> {
    let checkpoint: ferrodoc_ir::Document = serde_json::from_slice(checkpoint_json)?;
    let manifest: ferrodoc_ir::DocumentStateManifest = serde_json::from_slice(manifest_json)?;
    let source = Sha256Digest::of_bytes(source_pdf);
    checkpoint.validate_evidence_grade().map_err(ir_error)?;
    let digest = checkpoint_digest(&checkpoint)?;
    if checkpoint.input_digest.to_string() != source.0
        || manifest
            .materialized_ir_checkpoint
            .as_ref()
            .is_none_or(|reference| reference.document_ir_logical_sha256.to_string() != digest.0)
    {
        return Err(FerrodocBridgeError::WrongState);
    }
    let initial = ferrodoc_ir::Document {
        pages: vec![],
        ..checkpoint
    };
    drop(checkpoint.pages);
    let deltas = delta_json
        .iter()
        .map(|bytes| serde_json::from_slice(bytes))
        .collect::<Result<Vec<ferrodoc_ir::EvidenceDelta>, _>>()?;
    let actual = ferrodoc_ir::materialize_state(&initial, &deltas, &manifest).map_err(ir_error)?;
    drop(deltas);
    if checkpoint_digest(&actual)? != digest {
        return Err(FerrodocBridgeError::WrongState);
    }
    let mut pages = Vec::with_capacity(actual.pages.len());
    for page in actual.pages {
        let ordered = page.regions_in_reading_order().map_err(ir_error)?;
        let mut page_roots = BTreeSet::new();
        for observation in ordered.iter().flat_map(|r| &r.evidence) {
            if page.is_source_text(observation, actual.input_digest) {
                page_roots.insert(observation.id.to_string());
            }
        }
        let mut projected: FerrodocPage = serde_json::from_slice(&serde_json::to_vec(&page)?)?;
        let mut indexed: BTreeMap<_, _> = projected
            .regions
            .drain(..)
            .map(|r| (r.id.clone(), r))
            .collect();
        projected.regions = ordered
            .iter()
            .map(|r| {
                indexed
                    .remove(r.id.as_str())
                    .expect("canonical region exists")
            })
            .collect();
        pages.push(project_page(&projected, Some(&page_roots))?);
    }
    Ok(Fdx2Document {
        schema_version: format!(
            "ferrodoc-document-ir/{}.{}",
            manifest.ir_schema.major, manifest.ir_schema.minor
        ),
        source_pdf_sha256: source,
        document_state_id: manifest.id().map_err(ir_error)?.to_string(),
        document_ir_logical_sha256: Some(digest),
        pages,
    })
}

fn checkpoint_digest(
    document: &ferrodoc_ir::Document,
) -> Result<Sha256Digest, FerrodocBridgeError> {
    let mut hasher = Sha256::new();
    serde_json::to_writer(&mut hasher, document)?;
    Ok(Sha256Digest(format!("{:x}", hasher.finalize())))
}

fn ir_error(error: ferrodoc_ir::IrError) -> FerrodocBridgeError {
    FerrodocBridgeError::InvalidDelta(error.to_string())
}

fn project_page(
    page: &FerrodocPage,
    page_roots: Option<&BTreeSet<String>>,
) -> Result<Fdx2Page, FerrodocBridgeError> {
    let legacy_fixture = page_roots.is_none();
    let mut output = Fdx2Page {
        page_id: page.id.clone(),
        title_blocks: vec![],
        headings: vec![],
        paragraphs: vec![],
        tables: vec![],
    };
    let mut heading_path = vec![];
    let mut last_table = None;
    let observed = |item: &FerrodocEvidence| page_roots.is_some_and(|ids| ids.contains(&item.id));
    let observations: BTreeMap<_, _> = page
        .regions
        .iter()
        .flat_map(|region| {
            region
                .evidence
                .iter()
                .filter(|e| observed(e))
                .map(move |e| (e.id.as_str(), (region, e)))
        })
        .collect();
    for region in &page.regions {
        if !legacy_fixture && region.selected.is_none() {
            continue;
        }
        match region.kind.as_str() {
            "heading" => {
                let Some(evidence) = grounded_text(region, &observed, legacy_fixture)? else {
                    continue;
                };
                let mapped = map_text(page, region, evidence)?;
                if !legacy_fixture {
                    heading_path.clear();
                }
                if infer_regime(&evidence_text(evidence)?).is_some() {
                    heading_path = vec![evidence_text(evidence)?];
                    output.headings.push(mapped);
                } else if output.title_blocks.is_empty() {
                    output.title_blocks.push(mapped);
                } else {
                    output.headings.push(mapped);
                }
                last_table = None;
            }
            "paragraph" => {
                if let Some(evidence) = grounded_text(region, &observed, legacy_fixture)? {
                    let mapped = map_text(page, region, evidence)?;
                    if !legacy_fixture && infer_regime(&mapped.text).is_some() {
                        heading_path = vec![mapped.text.clone()];
                        output.headings.push(mapped);
                    } else {
                        output.paragraphs.push(mapped);
                    }
                }
                last_table = None;
            }
            "table" => {
                let evidence = match selected_table(region) {
                    Ok(item) => item,
                    Err(_) if !legacy_fixture => continue,
                    Err(error) => return Err(error),
                };
                let FerrodocEvidenceContent::Table {
                    rows,
                    columns,
                    cells,
                } = &evidence.content
                else {
                    unreachable!("selected_table checked content");
                };
                if !legacy_fixture
                    && cells
                        .iter()
                        .flat_map(|cell| &cell.source_spans)
                        .any(|span| !observations.contains_key(span.evidence_id.as_str()))
                {
                    return Err(FerrodocBridgeError::InvalidDelta(
                        "unrooted table source span".into(),
                    ));
                }
                let relations = evidence
                    .engine_metadata
                    .get(ferrodoc_ir::TABLE_RELATIONS_KEY)
                    .map(|value| {
                        serde_json::from_value::<ferrodoc_ir::TableRelations>(value.clone())
                    })
                    .transpose()?;
                let header_rows = if let Some(relations) = &relations {
                    let count = u32::try_from(relations.column_header_rows.len())
                        .map_err(|_| FerrodocBridgeError::InvalidGeometry)?;
                    if !relations.column_header_rows.iter().copied().eq(0..count) || count > *rows {
                        return Err(FerrodocBridgeError::InvalidDelta(
                            "unsupported table header rows".into(),
                        ));
                    }
                    count
                } else {
                    u32::from(legacy_fixture)
                };
                let mut mapped_cells = cells
                    .iter()
                    .map(|cell| map_cell(page, evidence, cell))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut footnotes = Vec::new();
                let mut ambiguous_qualifiers = relations
                    .as_ref()
                    .is_some_and(|r| !r.unresolved_markers.is_empty());
                if !legacy_fixture {
                    for (cell, source) in mapped_cells.iter_mut().zip(cells) {
                        cell.markers.clear();
                        if source.geometry.is_some()
                            && cells.iter().any(|other| {
                                (other.row, other.column) != (cell.row, cell.column)
                                    && other.geometry == source.geometry
                            })
                        {
                            cell.geometry.clear();
                            cell.geometry_quality = GeometryQuality::PageOnly;
                        }
                    }
                    for note in relations.iter().flat_map(|item| &item.footnotes) {
                        // FDX2 has one text anchor per footnote. Retain the table while refusing
                        // promotion when a note needs several independently grounded records.
                        if note.marker_evidence_id.is_some()
                            || !note.continuation_evidence_ids.is_empty()
                        {
                            ambiguous_qualifiers = true;
                            continue;
                        }
                        let (owner, observation) = observations
                            .get(note.note_evidence_id.as_str())
                            .ok_or_else(|| {
                                FerrodocBridgeError::InvalidDelta("unresolved table note".into())
                            })?;
                        for position in &note.cells {
                            let cell = mapped_cells
                                .iter_mut()
                                .find(|cell| {
                                    cell.row == position.row && cell.column == position.column
                                })
                                .ok_or_else(|| {
                                    FerrodocBridgeError::InvalidDelta(
                                        "unresolved table note cell".into(),
                                    )
                                })?;
                            cell.markers.push(note.marker.clone());
                        }
                        footnotes.push(Fdx2Footnote {
                            marker: note.marker.clone(),
                            evidence: map_text(page, owner, observation)?,
                        });
                    }
                }
                let mut conditions = Vec::new();
                for id in relations.iter().flat_map(|r| &r.condition_evidence_ids) {
                    let (owner, observation) = observations.get(id.as_str()).ok_or_else(|| {
                        FerrodocBridgeError::InvalidDelta("unresolved table condition".into())
                    })?;
                    conditions.push(map_text(page, owner, observation)?);
                }
                output.tables.push(Fdx2Table {
                    region_id: region.id.clone(),
                    heading_path: heading_path.clone(),
                    rows: *rows,
                    columns: *columns,
                    header_rows,
                    conditions,
                    ambiguous_qualifiers,
                    cells: mapped_cells,
                    footnotes,
                    reconstruction_quality: evidence.geometry_quality.into(),
                });
                last_table = Some(output.tables.len() - 1);
            }
            "footnote" => {
                let Some(evidence) = grounded_text(region, &observed, legacy_fixture)? else {
                    continue;
                };
                if let Some(table_index) = last_table.filter(|_| legacy_fixture) {
                    let text = evidence_text(evidence)?;
                    let marker = leading_marker(&text).ok_or_else(|| {
                        FerrodocBridgeError::InvalidDelta("footnote has no marker".into())
                    })?;
                    output.tables[table_index].footnotes.push(Fdx2Footnote {
                        marker,
                        evidence: map_text(page, region, evidence)?,
                    });
                } else {
                    output.paragraphs.push(map_text(page, region, evidence)?);
                }
            }
            _ => {}
        }
    }
    // An explicitly linked condition or footnote can also have a selected paragraph on the page.
    let linked: BTreeSet<_> = output
        .tables
        .iter()
        .flat_map(|table| {
            table
                .footnotes
                .iter()
                .map(|note| &note.evidence.evidence_id)
                .chain(table.conditions.iter().map(|e| &e.evidence_id))
        })
        .collect();
    output
        .paragraphs
        .retain(|e| !linked.contains(&e.evidence_id));
    Ok(output)
}

pub fn compile_ferrodoc_analog_power_baseline(
    input: &FerrodocConformanceInput,
    producer: ProducerIdentity,
    vocabulary: &PredicateVocabularySnapshot,
    category_prior: Option<&str>,
) -> Result<DeterministicBaseline, FerrodocBridgeError> {
    let document = adapt_ferrodoc_document(input)?;
    compile_analog_power_baseline(&document, producer, vocabulary, category_prior)
        .map_err(FerrodocBridgeError::Baseline)
}

fn validate_pages(delta: &FerrodocEvidenceDelta) -> Result<(), FerrodocBridgeError> {
    let mut page_ids = BTreeSet::new();
    for page in &delta.new_pages {
        validate_stable_id("page", &page.id)?;
        if !page_ids.insert(&page.id) || page.bounds.page_index != page.index {
            return Err(FerrodocBridgeError::InvalidDelta(
                "duplicate/invalid page".into(),
            ));
        }
        let layer_ids: BTreeSet<_> = page.layers.iter().map(|layer| layer.id.as_str()).collect();
        for layer in &page.layers {
            validate_stable_id("layer", &layer.id)?;
        }
        let page_evidence: BTreeMap<_, _> = page
            .regions
            .iter()
            .flat_map(|region| &region.evidence)
            .map(|evidence| (evidence.id.as_str(), evidence))
            .collect();
        let page_evidence_count: usize = page
            .regions
            .iter()
            .map(|region| region.evidence.len())
            .sum();
        if page_evidence.len() != page_evidence_count {
            return Err(FerrodocBridgeError::InvalidDelta(
                "duplicate page evidence".into(),
            ));
        }
        let mut region_ids = BTreeSet::new();
        for region in &page.regions {
            validate_stable_id("region", &region.id)?;
            if !region_ids.insert(&region.id) || region.geometry.page_index != page.index {
                return Err(FerrodocBridgeError::InvalidDelta(
                    "duplicate/invalid region".into(),
                ));
            }
            let evidence_ids: BTreeSet<_> = region
                .evidence
                .iter()
                .map(|item| item.id.as_str())
                .collect();
            if evidence_ids.len() != region.evidence.len() {
                return Err(FerrodocBridgeError::InvalidDelta(
                    "duplicate evidence".into(),
                ));
            }
            for evidence in &region.evidence {
                validate_stable_id("evidence", &evidence.id)?;
                if !layer_ids.contains(evidence.layer_id.as_str())
                    || evidence
                        .geometry
                        .as_ref()
                        .is_some_and(|geometry| geometry.page_index != page.index)
                    || evidence.provenance.input_digest != delta.source_pdf_sha256
                {
                    return Err(FerrodocBridgeError::InvalidDelta(
                        "invalid evidence owner".into(),
                    ));
                }
                if let FerrodocEvidenceContent::Table { cells, .. } = &evidence.content {
                    for cell in cells {
                        if cell.source_spans.is_empty()
                            || cell
                                .source_spans
                                .iter()
                                .any(|span| !page_evidence.contains_key(span.evidence_id.as_str()))
                        {
                            return Err(FerrodocBridgeError::InvalidDelta(
                                "unresolved cell source span".into(),
                            ));
                        }
                        let mut reconstructed = String::new();
                        for span in &cell.source_spans {
                            validate_stable_id("evidence", &span.evidence_id)?;
                            if span.start > span.end {
                                return Err(FerrodocBridgeError::InvalidDelta(
                                    "invalid cell source span".into(),
                                ));
                            }
                            let source = page_evidence
                                .get(span.evidence_id.as_str())
                                .expect("checked source evidence");
                            let FerrodocEvidenceContent::Text { text } = &source.content else {
                                return Err(FerrodocBridgeError::InvalidDelta(
                                    "cell source span is not text".into(),
                                ));
                            };
                            let selected = text
                                .get(span.start as usize..span.end as usize)
                                .ok_or_else(|| {
                                    FerrodocBridgeError::InvalidDelta(
                                        "cell source span is not a UTF-8 range".into(),
                                    )
                                })?;
                            reconstructed.push_str(selected);
                        }
                        if reconstructed != cell.text {
                            return Err(FerrodocBridgeError::InvalidDelta(
                                "cell text differs from source spans".into(),
                            ));
                        }
                    }
                }
            }
            if let Some(selected) = &region.selected
                && (selected.evidence_ids.is_empty()
                    || selected
                        .evidence_ids
                        .iter()
                        .any(|id| !evidence_ids.contains(id.as_str())))
            {
                return Err(FerrodocBridgeError::InvalidDelta(
                    "invalid selected view".into(),
                ));
            }
        }
    }
    Ok(())
}

fn grounded_text<'a>(
    region: &'a FerrodocRegion,
    observed: &impl Fn(&FerrodocEvidence) -> bool,
    legacy_fixture: bool,
) -> Result<Option<&'a FerrodocEvidence>, FerrodocBridgeError> {
    if legacy_fixture {
        return selected_text(region).map(Some);
    }
    let Some(view) = &region.selected else {
        return Ok(None);
    };
    for id in &view.evidence_ids {
        let Some(item) = region.evidence.iter().find(|item| item.id == *id) else {
            continue;
        };
        if !matches!(item.content, FerrodocEvidenceContent::Text { .. }) {
            continue;
        }
        if observed(item) {
            return Ok(Some(item));
        }
        if let Some(raw) = region
            .evidence
            .iter()
            .find(|raw| raw.content == item.content && observed(raw))
        {
            return Ok(Some(raw));
        }
    }
    Ok(None)
}

fn selected_text(region: &FerrodocRegion) -> Result<&FerrodocEvidence, FerrodocBridgeError> {
    selected_evidence(region, |content| {
        matches!(content, FerrodocEvidenceContent::Text { .. })
    })
}

fn selected_table(region: &FerrodocRegion) -> Result<&FerrodocEvidence, FerrodocBridgeError> {
    selected_evidence(region, |content| {
        matches!(content, FerrodocEvidenceContent::Table { .. })
    })
}

fn selected_evidence(
    region: &FerrodocRegion,
    accepts: impl Fn(&FerrodocEvidenceContent) -> bool,
) -> Result<&FerrodocEvidence, FerrodocBridgeError> {
    let selected = region
        .selected
        .as_ref()
        .ok_or(FerrodocBridgeError::NoSelectedEvidence)?;
    selected
        .evidence_ids
        .iter()
        .find_map(|id| {
            region
                .evidence
                .iter()
                .find(|evidence| &evidence.id == id && accepts(&evidence.content))
        })
        .ok_or(FerrodocBridgeError::NoSelectedEvidence)
}

fn evidence_text(evidence: &FerrodocEvidence) -> Result<String, FerrodocBridgeError> {
    match &evidence.content {
        FerrodocEvidenceContent::Text { text } => Ok(text.clone()),
        _ => Err(FerrodocBridgeError::NoSelectedEvidence),
    }
}

fn map_text(
    page: &FerrodocPage,
    region: &FerrodocRegion,
    evidence: &FerrodocEvidence,
) -> Result<Fdx2TextEvidence, FerrodocBridgeError> {
    Ok(Fdx2TextEvidence {
        evidence_id: evidence.id.clone(),
        region_id: region.id.clone(),
        text: evidence_text(evidence)?,
        geometry: normalized_geometry(
            page,
            evidence.geometry.as_ref(),
            evidence.geometry_quality,
            &evidence.provenance.input_digest,
        )?,
        geometry_quality: if evidence.geometry.is_some() {
            evidence.geometry_quality.into()
        } else {
            GeometryQuality::Unknown
        },
    })
}

fn map_cell(
    page: &FerrodocPage,
    table_evidence: &FerrodocEvidence,
    cell: &FerrodocTableCell,
) -> Result<Fdx2Cell, FerrodocBridgeError> {
    let span = cell.source_spans.first().ok_or_else(|| {
        FerrodocBridgeError::InvalidDelta("table cell lacks source evidence".into())
    })?;
    let source_evidence_ids: BTreeSet<_> = cell
        .source_spans
        .iter()
        .map(|span| span.evidence_id.clone())
        .collect();
    Ok(Fdx2Cell {
        evidence_id: span.evidence_id.clone(),
        source_evidence_ids: source_evidence_ids.into_iter().collect(),
        row: cell.row,
        column: cell.column,
        row_span: cell.row_span,
        column_span: cell.column_span,
        text: cell.text.clone(),
        markers: bracket_markers(&cell.text),
        geometry: normalized_geometry(
            page,
            cell.geometry.as_ref(),
            cell.geometry_quality,
            &table_evidence.provenance.input_digest,
        )?,
        geometry_quality: if cell.geometry.is_some() {
            cell.geometry_quality.into()
        } else {
            GeometryQuality::Unknown
        },
    })
}

fn normalized_geometry(
    page: &FerrodocPage,
    geometry: Option<&FerrodocPageRect>,
    quality: FerrodocGeometryQuality,
    input_digest: &str,
) -> Result<Vec<SourceGeometry>, FerrodocBridgeError> {
    if matches!(
        quality,
        FerrodocGeometryQuality::PageOnly | FerrodocGeometryQuality::Unknown
    ) {
        return Ok(vec![]);
    }
    let Some(geometry) = geometry else {
        return Ok(vec![]);
    };
    let bounds = &page.bounds.rect;
    let (x, y, width, height) = match (geometry.rect.space.as_str(), geometry.rect.unit.as_str()) {
        ("pdf", "point") => (bounds.x, bounds.y, bounds.width, bounds.height),
        ("normalized", "ratio") => (0., 0., 1., 1.),
        ("image", "pixel") => {
            let mut matching = page
                .artifacts
                .iter()
                .filter(|item| item["digest"] == input_digest);
            let artifact = matching
                .next()
                .ok_or(FerrodocBridgeError::InvalidGeometry)?;
            if matching.next().is_some() {
                return Err(FerrodocBridgeError::InvalidGeometry);
            }
            (
                0.,
                0.,
                artifact["width"]
                    .as_f64()
                    .ok_or(FerrodocBridgeError::InvalidGeometry)?,
                artifact["height"]
                    .as_f64()
                    .ok_or(FerrodocBridgeError::InvalidGeometry)?,
            )
        }
        _ => return Err(FerrodocBridgeError::InvalidGeometry),
    };
    if width <= 0.0 || height <= 0.0 || geometry.page_index != page.index {
        return Err(FerrodocBridgeError::InvalidGeometry);
    }
    let rect = &geometry.rect;
    let normalized = SourceGeometry {
        left: (rect.x - x) / width,
        top: (rect.y - y) / height,
        right: (rect.x - x + rect.width) / width,
        bottom: (rect.y - y + rect.height) / height,
    };
    normalized
        .validate()
        .map_err(|_| FerrodocBridgeError::InvalidGeometry)?;
    Ok(vec![normalized])
}

fn bracket_markers(text: &str) -> Vec<String> {
    let mut markers = vec![];
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let Some(end) = rest[start + 1..].find(']') else {
            break;
        };
        let marker = &rest[start + 1..start + 1 + end];
        if !marker.is_empty()
            && marker
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            markers.push(marker.into());
        }
        rest = &rest[start + end + 2..];
    }
    markers.sort();
    markers.dedup();
    markers
}

fn leading_marker(text: &str) -> Option<String> {
    let rest = text.trim().strip_prefix('[')?;
    let (marker, _) = rest.split_once(']')?;
    (!marker.is_empty()).then(|| marker.to_string())
}

fn validate_digest(value: &str) -> Result<(), FerrodocBridgeError> {
    Sha256Digest(value.into())
        .validate()
        .map_err(|_| FerrodocBridgeError::InvalidDigest)
}

fn validate_stable_id(prefix: &str, value: &str) -> Result<(), FerrodocBridgeError> {
    let digest = value
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .ok_or(FerrodocBridgeError::InvalidStableId)?;
    validate_digest(digest).map_err(|_| FerrodocBridgeError::InvalidStableId)
}

#[derive(Debug)]
pub enum FerrodocBridgeError {
    Baseline(BaselineError),
    ContractLockMismatch,
    InvalidDelta(String),
    InvalidDigest,
    InvalidGeometry,
    InvalidStableId,
    Json(serde_json::Error),
    NoSelectedEvidence,
    StaleTarget,
    UnsupportedSchema,
    UnresolvedInputStatePrecondition,
    WrongPageQualifiedTarget,
    WrongState,
}

impl std::fmt::Display for FerrodocBridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for FerrodocBridgeError {}

impl From<serde_json::Error> for FerrodocBridgeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
