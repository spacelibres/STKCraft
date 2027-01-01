//! Offline Lean recheck and a toolchain-free drift gate. Neither authorizes algorithm claims.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};
use stkcraft_mathlib::{
    evidence::{ALLOWED_AXIOMS, KeplerCertificate, LEAN_VERSION, MATHLIB_REV, ScopedProof, VANGUARD_BITS},
    formulas,
};

const FILE: &str = "crates/mathlib/proof-evidence.json";
const SCIENCE: &str = "formal/Stkcraft/Scientific.lean";
const MANIFEST: &str = "formal/lake-manifest.json";

mod modules;

// A separate check for the finite-set step of the interval sweep. It
// doesn't change the statement or identity of any numerical formula.
const TRANSITION_PROOF: &str = r"
theorem Stkcraft.timeline_group (active starts stops : Finset ℕ) (member : ℕ → ℕ)
    (k : ℕ) :
    let next := (active \ stops) ∪ starts
    (∀ j, j ∈ next ↔ (j ∈ active ∧ j ∉ stops) ∨ j ∈ starts) ∧
    (∀ i ∈ starts, i ∈ next) ∧
    (∀ i ∈ next, ∀ j, member j = member i → (insert j next).image member = next.image member) ∧
    (¬ k ≤ (active.image member).card ∧ k ≤ (next.image member).card ↔
      (active.image member).card < k ∧ k ≤ (next.image member).card) ∧
    (k ≤ (active.image member).card ∧ ¬ k ≤ (next.image member).card ↔
      k ≤ (active.image member).card ∧ (next.image member).card < k) := by
  refine ⟨fun j => by simp only [Finset.mem_union, Finset.mem_sdiff], ?_, ?_, ?_, ?_⟩
  · exact fun _ hi => Finset.mem_union.mpr (Or.inr hi)
  · intro i present j same
    rw [Finset.image_insert, same, Finset.insert_eq_of_mem (Finset.mem_image_of_mem member present)]
  · simp only [not_le]
  · simp only [not_le]
";

const MAP_SEAM_PROOF: &str = r"
-- Schematic equirectangular line. For a crossing, x and z are
-- nonnegative distances from the two markers to their nearest borders.
theorem Stkcraft.strand_map_seam (w d x z a b : ℝ)
    (crossing : w / 2 < d) (width : x + z = w - d)
    (hx : 0 ≤ x) (hz : 0 ≤ z) (nonzero : 0 < x + z) :
    x + z < d ∧ (0 ≤ x / (x + z) ∧ x / (x + z) ≤ 1) ∧
    a + (b - a) * (x / (x + z)) = b + (a - b) * (z / (x + z)) := by
  refine ⟨by linarith, ⟨div_nonneg hx nonzero.le, (div_le_one nonzero).2 (le_add_of_nonneg_right hz)⟩, ?_⟩
  field_simp [ne_of_gt nonzero]
  ring
";

const FRAME_PROOF: &str = r"
-- At the cursor the first span ending strictly after t is the only
-- possible match. A sample cannot outlive its original window.
theorem Stkcraft.strand_frame (pastEnd start valid stop futureStart t : ℤ)
    (past : pastEnd ≤ t) (order : start ≤ valid ∧ valid ≤ stop)
    (candidate : t < stop) (future : stop ≤ futureStart) :
    ¬ t < pastEnd ∧ ¬ futureStart ≤ t ∧
    ((start ≤ t ∧ t < stop ∧ t < valid) ↔ (start ≤ t ∧ t < valid)) ∧
    ((start ≤ t ∧ t < stop ∧ ¬ t < valid) ↔ (valid ≤ t ∧ t < stop)) ∧
    (∀ a b : ℤ, a ≤ start → valid ≤ b → start ≤ t → t < valid → a ≤ t ∧ t < b) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · omega
  · omega
  · omega
  · omega
  · intro a b lo hi left right
    omega
";

const SAMPLING_PROOF: &str = r"
-- Integer sample cells are half-open. With neither endpoint in the
-- interior, membership of a supplied strand window is constant in a cell.
theorem Stkcraft.strand_sampling (a b now next t : ℤ)
    (cell : now ≤ t ∧ t < next)
    (start_edge : a ≤ now ∨ next ≤ a) (end_edge : b ≤ now ∨ next ≤ b) :
    ((a ≤ now ∧ now < b) ↔ (a ≤ t ∧ t < b)) ∧
    ((a ≤ now ∧ now < b) → next ≤ b) ∧
    (∀ p event step : ℤ, p < event → event ≤ p + step →
      0 ≤ p + step - event ∧ p + step - event < step) ∧
    (∀ served shown valid : ℤ, valid ≤ served → valid ≤ shown →
      0 ≤ served - valid ∧ 0 ≤ shown - valid ∧
      shown - served = (shown - valid) - (served - valid)) := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · omega
  · omega
  · intro p event step prior bound
    omega
  · intro served shown valid below shownBound
    omega
";

const ROUTING_PROOF: &str = r"
-- One gap-free component, padded at its end. Times are TAI offsets.
-- A legal competitor can stop inside any live interval. The longest
-- policy reaches at least the end of every interval already started.
-- A valid greedy schedule therefore reaches the goal in no more legs.
theorem Stkcraft.duration_routing (windows : Set (ℤ × ℤ)) (g alt : ℕ → ℤ)
    (same : g 0 = alt 0) (advance : ∀ n, g n ≤ g (n + 1))
    (furthest : ∀ n a b, (a,b) ∈ windows → a ≤ g n → b ≤ g (n + 1))
    (valid : ∀ n, alt (n + 1) ≤ alt n ∨
      ∃ a b, (a,b) ∈ windows ∧ a ≤ alt n ∧ alt (n + 1) ≤ b) :
    (∀ t x y : ℤ, x - t ≤ y - t ↔ x ≤ y) ∧
    (∀ n, alt n ≤ g n) ∧
    (∀ target : ℤ, ∀ first k : ℕ, (∀ j < first, g j < target) →
      target ≤ alt k → first ≤ k) := by
  have ahead : ∀ n, alt n ≤ g n := by
    intro n
    induction n with
    | zero => exact le_of_eq same.symm
    | succ n ih =>
      rcases valid n with hold | ⟨a, b, hw, start, stop⟩
      · exact le_trans hold (le_trans ih (advance n))
      · exact le_trans stop (furthest n a b hw (le_trans start ih))
  refine ⟨?_, ahead, ?_⟩
  · intro t x y
    omega
  · intro target first k before hit
    exact le_of_not_gt (fun lt => (not_lt_of_ge (le_trans hit (ahead k))) (before k lt))
";

const CHAIN_PROOF: &str = r"
-- A path is a list of directed connection IDs. The graph validator supplies
-- the family of complete, nonempty paths. Each link contributes its own
-- half-open windows, in signed TAI ticks. A witness must be a single path.
theorem Stkcraft.chain_access (period : Set ℤ) (paths : Set (List ℕ))
    (link : ℕ → Set ℤ) :
    let available := ⋃ p ∈ paths, ⋂ e ∈ p, link e
    let complete := period ∩ available
    let gaps := period \ available
    (∀ t, t ∈ complete ↔ t ∈ period ∧ ∃ p ∈ paths, ∀ e ∈ p, t ∈ link e) ∧
    (∀ t, t ∈ gaps ↔ t ∈ period ∧ ∀ p ∈ paths, ∃ e ∈ p, t ∉ link e) ∧
    complete ∪ gaps = period ∧ Disjoint complete gaps := by
  dsimp only
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro t
    simp only [Set.mem_inter_iff, Set.mem_iUnion, Set.mem_iInter, exists_prop]
  · intro t
    simp only [Set.mem_diff, Set.mem_iUnion, Set.mem_iInter]
    push_neg
    rfl
  · ext t
    simp only [Set.mem_union, Set.mem_inter_iff, Set.mem_diff]
    tauto
  · exact Set.disjoint_left.mpr (fun _ h k => k.2 h.2)
";

// The ISS archives need not have an exact handoff. Prove the touching
// case universally and keep this regression separate from archive evidence.
const PAIR_TOUCH: &str = r"
namespace Stkcraft

theorem pair_touch (x y z : ℤ) (hxy : x < y) (hyz : y < z) :
    pairMinus [(x,y)] [(y,z)] = [(x,y)] ∧
    pairMinus [(y,z)] [(x,y)] = [(y,z)] ∧
    pairXor [(x,y)] [(y,z)] = [(x,z)] ∧
    pairXor [(y,z)] [(x,y)] = [(x,z)] ∧
    pairTotal (pairXor [(x,y)] [(y,z)]) = (y-x) + (z-y) := by
  simp [pairXor, pairMinus, pairSort, pairPut, pairRuns, pairJoin, pairRemove,
        pairCut, pairTotal, hxy, hyz, le_of_lt hxy, not_le_of_gt hxy]

end Stkcraft
";

// Log only bounded audit counts/flags, never process output, paths or source text.
macro_rules! audited {
    ($name:literal, $inputs:expr, $body:block) => {{
        let result: Result<_> = (|| $body)();
        stkcraft_trace::function_result(concat!("xtask::proofs::", $name), || serde_json::json!({
            "input":$inputs,"output":{"ok":result.is_ok()},"error":result.is_err()
        }));
        result
    }}
}

#[cfg(test)]
mod archives;
mod bundle;
mod difference;
mod duration;
mod extrema;
mod gap_extrema;
mod gaps;
mod geometry_proofs;
mod interval;
mod kepler;
mod offset;
mod ordinal;
mod partition;
mod pck;
mod timeline;

fn source(root: &Path, path: &str) -> Result<String> {
    audited!("source", serde_json::json!({"formal":path.starts_with("formal/")}), {
        let text = fs::read_to_string(root.join(path)).with_context(|| format!("cannot read {path}"))?;
        Ok(text.replace("\r\n", "\n"))
    })
}

// Every public kernel in these modules must have its own binding. The
// syntax audit does not cover macros, methods or other workspace crates.
fn bindings(root: &Path, specs: &BTreeMap<String, stkcraft_mathlib::FormulaSpec>) -> Result<()> {
    audited!("bindings", serde_json::json!({"formulas":specs.len()}), {
        let mut functions = BTreeSet::new();
        let mut tests = BTreeSet::new();
        for (index, file) in fs::read_dir(root.join("crates/mathlib/src/formulas"))?.enumerate() {
            ensure!(index < 128, "too many formula source files");
            let file = file?;
            ensure!(file.file_type()?.is_file(), "nested or linked module requires explicit inventory support");
            let name = file.file_name().into_string().map_err(|_| anyhow::anyhow!("invalid formula module"))?;
            let Some(domain) = name.strip_suffix(".rs") else { continue };
            ensure!(file.file_type()?.is_file() && file.metadata()?.len() < 4_194_304, "invalid formula source");
            let ast = syn::parse_file(&source(root, &format!("crates/mathlib/src/formulas/{name}"))?)?;
            let test_modules = ast.items.iter().filter_map(|item| match item {
                syn::Item::Mod(m) if m.ident == "tests" => m.content.as_ref().map(|(_, items)| items),
                _ => None,
            });
            for item in ast.items.iter().chain(test_modules.flatten()) {
                let syn::Item::Fn(f) = item else { continue };
                if f.attrs.iter().any(|a| a.path().is_ident("test")) {
                    tests.insert(format!("{domain}::{}", f.sig.ident));
                }
            }
            for item in ast.items {
                if let syn::Item::Fn(f) = item {
                    let id = format!("{domain}::{}", f.sig.ident);
                    if matches!(f.vis, syn::Visibility::Public(_))
                        && f.sig.ident != "specs"
                        && !matches!(id.as_str(), "mod::catalog" | "mod::registry" | "mod::catalog_len")
                    {
                        ensure!(functions.insert(id), "duplicate public formula function");
                    }
                }
            }
        }
        for spec in specs.values() {
            let domain = spec.domain.as_str();
            let imp = &spec.implementation;
            let (test, criterion) = stkcraft_mathlib::evidence::test_contract(&spec.id).context("missing test contract")?;
            ensure!(
                tests.contains(&format!("{domain}::{test}")) && spec.tests.iter().any(|t| t.tolerance.as_deref() == Some(criterion)),
                "missing Rust regression or mismatched acceptance criterion for {}",
                spec.id
            );
            ensure!(
                imp.crate_name == "stkcraft-mathlib"
                    && imp.module == format!("formulas::{domain}")
                    && functions.remove(&format!("{domain}::{}", imp.item)),
                "missing or duplicate public Rust implementation for {}",
                spec.id
            );
        }
        ensure!(functions.is_empty(), "unregistered public formula functions: {functions:?}");
        Ok(())
    })
}

// The three audited values are positive normal binary64 numbers in [1/8,1/2).
// Restrict the decoder to those exponents rather than silently rounding a general input.
fn exact_dyadic(bits: u64) -> Result<String> {
    audited!("exact_dyadic", serde_json::json!({"binary64":format!("{bits:016x}")}), {
        let d = stkcraft_mathlib::binary64::decode(f64::from_bits(bits)).context("nonfinite certificate value")?;
        ensure!(d.coefficient > 0 && matches!(d.power, 1020 | 1021), "unsupported certificate exponent or sign");
        let shift = stkcraft_mathlib::binary64::POWER_BIAS.checked_sub(d.power).context("certificate scale")?;
        let denominator = 1u64.checked_shl(shift).context("certificate denominator")?;
        Ok(format!("{}/{denominator}", d.coefficient))
    })
}

fn output_claim() -> Result<KeplerCertificate> {
    audited!("output_claim", serde_json::json!({"formula":"orbit.twobody.kepler","bits":VANGUARD_BITS}), {
        let [e, m, x] = VANGUARD_BITS.map(f64::from_bits);
        let actual = formulas::orbit::kepler_equation(e, m).context("missing case 00005 solution")?;
        ensure!(actual.to_bits() == x.to_bits(), "case 00005 output differs from the audited binary64 value");
        let [e, m, x] = VANGUARD_BITS.map(exact_dyadic);
        let statement = format!("∃ E : ℝ, Stkcraft.keplerMean ({}) E = {} ∧ |{} - E| ≤ 1/1000000000000000", e?, m?, x?);
        let [eccentricity_bits, mean_rad_bits, eccentric_rad_bits] = VANGUARD_BITS.map(|v| format!("{v:016x}"));
        Ok(KeplerCertificate {
            theorem: "Stkcraft.kepler_00005".into(),
            statement,
            source:
                "Vallado et al., AIAA 2006-6753 Rev 3, 00005 epoch. Two-body equation only. Excludes decimal input conversion, propagation and SGP4."
                    .into(),
            eccentricity_bits,
            mean_rad_bits,
            eccentric_rad_bits,
            absolute_error_rad: "1e-15".into(),
            axioms: vec![],
        })
    })
}

// The outside implementation can change while every formula file stays
// identical. Bind only its registry package, so unrelated lockfile updates
// cannot invalidate mathematical evidence. Local overrides lack this identity.
fn provider_identity(lock: &str, package: &'static str) -> Result<String> {
    audited!("provider_identity", serde_json::json!({"package":package,"bytes":lock.len()}), {
        let parsed = lock.parse::<toml_edit::DocumentMut>()?;
        let packages = parsed.get("package").and_then(|v| v.as_array_of_tables()).context("missing package list")?;
        let named = || packages.iter().filter(|p| p.get("name").and_then(|v| v.as_str()) == Some(package));
        // The host clock adapter shares the registry name. Only the actual workspace
        // package can be excluded, otherwise a second source could escape the audit.
        let adapter = |p: &&toml_edit::Table| {
            package == "stkcraft-time"
                && p.get("source").is_none()
                && p.get("checksum").is_none()
                && p.get("version").and_then(|v| v.as_str()) == Some(env!("CARGO_PKG_VERSION"))
                && p.get("dependencies").and_then(|v| v.as_array()).is_some_and(|a| a.iter().any(|v| v.as_str() == Some("stkcraft-modules")))
        };
        if package == "stkcraft-time" {
            ensure!(named().filter(adapter).count() == 1, "expected one workspace time adapter");
        }
        let mut found = named().filter(|p| !adapter(p));
        let provider = found.next().with_context(|| format!("missing provider {package}"))?;
        ensure!(found.next().is_none(), "ambiguous provider {package}");
        let field = |key: &str| provider.get(key).and_then(|v| v.as_str()).context("incomplete package identity");
        let source = field("source")?;
        ensure!(source == "registry+https://github.com/rust-lang/crates.io-index", "unregistered provider {package}");
        let version = field("version")?.parse::<semver::Version>()?;
        let checksum = field("checksum")?;
        ensure!(checksum.len() == 64 && checksum.bytes().all(|b| b.is_ascii_hexdigit()), "invalid checksum for {package}");
        if package == "stkcraft-time" {
            ensure!(checksum == stkcraft_modules::releases::TIME_SHA256, "unexpected time provider");
        }
        Ok(format!("{package}@{version}#{checksum}"))
    })
}

fn expected(root: &Path, library: &bundle::Sources) -> Result<Vec<ScopedProof>> {
    audited!("expected", serde_json::json!({"mathlib":MATHLIB_REV,"sources":library.len()}), {
        partition::check_binding(root)?;
        duration::check_binding(root)?;
        ordinal::check_binding(root)?;
        gaps::check_binding(root)?;
        difference::check_binding(root)?;
        offset::check_binding(root)?;
        extrema::check_binding(root)?;
        gap_extrema::check_binding(root)?;
        ensure!(
            format!("{:x}", Sha256::digest(PAIR_TOUCH)) == "6c4336ac82b104c323eaea535b865d837de93a8e368621c4e6a10f29f48ad51d",
            "changed handoff proposition"
        );
        ensure!(format!("{:x}", Sha256::digest(CHAIN_PROOF)) == stkcraft_mathlib::CHAIN_PROOF_SHA256, "unexpected chain access proposition");
        ensure!(format!("{:x}", Sha256::digest(ROUTING_PROOF)) == stkcraft_mathlib::ROUTING_PROOF_SHA256, "unexpected routing proposition");
        ensure!(format!("{:x}", Sha256::digest(SAMPLING_PROOF)) == stkcraft_mathlib::SAMPLING_PROOF_SHA256, "unexpected sampling proposition");
        ensure!(format!("{:x}", Sha256::digest(FRAME_PROOF)) == stkcraft_mathlib::FRAME_PROOF_SHA256, "unexpected strand frame proposition");
        ensure!(format!("{:x}", Sha256::digest(MAP_SEAM_PROOF)) == stkcraft_mathlib::MAP_SEAM_PROOF_SHA256, "unexpected map seam proposition");
        let group_hash = format!("{:x}", Sha256::digest(TRANSITION_PROOF.as_bytes()));
        ensure!(group_hash == stkcraft_mathlib::TRANSITION_PROOF_SHA256, "unexpected timeline proposition {group_hash}");
        // Hash the same ordered source bytes for a local build and for an independent provider.
        let mut digest = Sha256::new();
        for file in bundle::FILES {
            let text = library.get(file).context("missing proof source")?;
            if file.ends_with(".lean") && !file.ends_with("lakefile.lean") {
                ensure!(
                    !text.contains('#') && !text.split_whitespace().any(|w| matches!(w, "sorry" | "admit" | "axiom" | "unsafe")),
                    "unsupported Lean directive in {file}"
                );
            }
            digest.update(file);
            digest.update((text.len() as u64).to_be_bytes());
            digest.update(text);
        }
        for file in ["crates/mathlib/src/formulas/mod.rs", "crates/mathlib/src/evidence.rs"] {
            let text = source(root, file)?;
            digest.update(file);
            digest.update((text.len() as u64).to_be_bytes());
            digest.update(text);
        }
        ensure!(
            library.get("formal/lean-toolchain").context("missing toolchain")?.trim() == format!("leanprover/lean4:v{LEAN_VERSION}"),
            "Lean pin mismatch"
        );
        let manifest: serde_json::Value = serde_json::from_str(library.get(MANIFEST).context("missing manifest")?)?;
        ensure!(
            manifest["packages"].as_array().is_some_and(|pkgs| pkgs.iter().any(|p| p["name"] == "mathlib" && p["rev"] == MATHLIB_REV)),
            "mathlib pin mismatch"
        );
        let lock = source(root, "Cargo.lock")?;
        let geometry = provider_identity(&lock, "stkcraft-geocalc")?;
        let mut specs = formulas::catalog().into_iter().map(|spec| (spec.id.clone(), spec)).collect::<BTreeMap<_, _>>();
        ensure!(specs.len() == formulas::catalog_len() && !specs.is_empty(), "invalid registry count");
        bindings(root, &specs)?;
        let mut rows = Vec::new();
        let mut seen = BTreeSet::new();
        let text = library.get(SCIENCE).context("missing scoped declarations")?;
        for block in text.split("\n-- formula ").skip(1) {
            let (id, rest) = block.split_once('\n').context("missing formula id")?;
            // A bundle may contain untrusted text. Report no identifier until the host catalog recognizes it.
            let mut spec = specs.remove(id).context("unknown or duplicate formula in proof library")?;
            let (scope, rest) = rest.strip_prefix("-- scope ").and_then(|s| s.split_once('\n')).context("missing scope")?;
            let (open, rest) = rest.strip_prefix("-- open ").and_then(|s| s.split_once('\n')).context("missing open obligations")?;
            let (statement, _) = rest.strip_prefix("theorem ").and_then(|s| s.split_once(" := by")).context("missing theorem")?;
            let name = statement.split_whitespace().next().context("missing theorem name")?;
            ensure!(
                !scope.trim().is_empty()
                    && !open.trim().is_empty()
                    && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && seen.insert(name),
                "invalid theorem for {id}"
            );
            spec.lean = None; // Avoid hashing the very artifact being regenerated.
            stkcraft_mathlib::validate_spec(&spec)?;
            let mut hash = digest.clone();
            hash.update(serde_json::to_vec(&spec)?);
            hash.update(source(root, &format!("crates/mathlib/src/formulas/{}.rs", spec.domain.as_str()))?);
            if id.starts_with("time.julian.") {
                hash.update(source(root, "crates/modules/src/time/julian.rs")?);
                for package in ["chrono", "stkcraft-time"] {
                    hash.update(provider_identity(&lock, package)?.as_bytes());
                }
            }
            // Both the PSD runtime and exact Kepler witnesses depend on this decoder.
            // A change to its field interpretation must invalidate their bindings.
            if matches!(id, "stats.covariance.psd" | "orbit.twobody.kepler") {
                hash.update(source(root, "crates/mathlib/src/binary64.rs")?);
            }
            if id == "stats.covariance.psd" {
                for package in ["num-bigint", "num-integer", "num-traits"] {
                    hash.update(provider_identity(&lock, package)?.as_bytes());
                }
            }
            // The WGS84 axes now come from another crate. Hash the actual imported values
            // so changing the datum invalidates geodetic evidence even if frames.rs is untouched.
            if matches!(id, "frames.geodetic.wgs84" | "frames.geodetic.inverse" | "frames.geodetic.spheroid" | "frames.rotation.quaternion") {
                hash.update(geometry.as_bytes());
            }
            // The direction comes from GeoCalc, while the component order
            // and singularity policies live in the shared host adapter.
            // Re-audit both inputs even if the formula text did not change.
            if id == "sensor.fov.conic" {
                // Changing the upstream normalization can move an inclusive cone edge.
                hash.update(geometry.as_bytes());
            }
            if matches!(id, "access.aer.localHorizontal" | "access.aer.localRates" | "frames.geodetic.motion") {
                hash.update(geometry.as_bytes());
                hash.update(source(root, "crates/modules/src/horizontal.rs")?);
            }
            // RIC reuses the nadir axis conditioning and cross-product signs.
            if id == "frames.rotation.orbital" {
                hash.update(source(root, "crates/mathlib/src/formulas/sensor.rs")?);
            }
            // Both orientation and the element transform use the shared Mat3 / Quat primitives.
            if id.starts_with("frames.") || id == "orbit.twobody.elements" {
                hash.update(source(root, "crates/math/src/lib.rs")?);
            }
            // The generic forward operation takes its two axes as inputs, not WGS84 constants.
            if id.starts_with("frames.geodetic.") && id != "frames.geodetic.spheroid" {
                hash.update(b"WGS84:a_km,f");
                hash.update(formulas::frames::WGS84_A_KM.to_bits().to_be_bytes());
                hash.update(formulas::frames::WGS84_F.to_bits().to_be_bytes());
            }
            // The element state evaluates its orientation through the frames module.
            if id == "orbit.twobody.elements" {
                hash.update(source(root, "crates/mathlib/src/formulas/frames.rs")?);
            }
            let mut additional_outputs = Vec::new();
            if id == "orbit.twobody.kepler" {
                hash.update(source(root, "xtask/src/proofs/kepler.rs")?);
                for p in kepler::held_out()? {
                    hash.update(p.lean.as_bytes());
                    additional_outputs.push(p.cert);
                }
            }
            rows.push(ScopedProof {
                additional_outputs,
                certified_output: if id == "orbit.twobody.kepler" { Some(output_claim()?) } else { None },
                formula_id: id.into(),
                theorem: format!("Stkcraft.{name}"),
                scope: scope.into(),
                remaining: open.into(),
                statement: format!("theorem {statement}"),
                lean_version: LEAN_VERSION.into(),
                mathlib_rev: MATHLIB_REV.into(),
                inputs_sha256: format!("{:x}", hash.finalize()),
                axioms: Vec::new(),
            });
        }
        ensure!(specs.is_empty(), "formulas without scoped proofs: {:?}", specs.keys());
        Ok(rows)
    })
}

fn audit(rows: &mut [ScopedProof], requests: &mut [kepler::Proposal], timelines: &mut [timeline::Proposal], output: &str) -> Result<Vec<String>> {
    audited!("audit", serde_json::json!({"timelines":timelines.len(),"formulas":rows.len(),"additional":requests.len(),"bytes":output.len()}), {
        ensure!(!rows.is_empty(), "missing audit inputs");
        let mut lines = output.lines();
        let registered = rows.iter_mut().flat_map(|row| {
            std::iter::once((&row.theorem, &mut row.axioms))
                .chain(row.certified_output.iter_mut().chain(row.additional_outputs.iter_mut()).map(|c| (&c.theorem, &mut c.axioms)))
        });
        let custom = requests.iter_mut().map(|p| (&p.cert.theorem, &mut p.cert.axioms));
        let chain = String::from("Stkcraft.chain_access");
        let mut chain_axioms = Vec::new();
        let routing = String::from("Stkcraft.duration_routing");
        let mut routing_axioms = Vec::new();
        let sampling = String::from("Stkcraft.strand_sampling");
        let mut sampling_axioms = Vec::new();
        let frame = String::from("Stkcraft.strand_frame");
        let mut frame_axioms = Vec::new();
        let seam = String::from("Stkcraft.strand_map_seam");
        let mut seam_axioms = Vec::new();
        let group = String::from("Stkcraft.timeline_group");
        let mut group_axioms = Vec::new();
        let mut module_reports = modules::AUDITS.map(|(name, _)| (name.to_owned(), Vec::new()));
        let machine = String::from(interval::THEOREM);
        let mut machine_axioms = Vec::new();
        let partition = String::from(partition::THEOREM);
        let mut partition_axioms = Vec::new();
        let duration = String::from(stkcraft_compute_api::timeline::DURATION_THEOREM);
        let mut duration_axioms = Vec::new();
        let ordinal = String::from(stkcraft_compute_api::timeline::ORDINAL_THEOREM);
        let mut ordinal_axioms = Vec::new();
        let budget = String::from(stkcraft_compute_api::timeline::ORDINAL_PARTITION_THEOREM);
        let mut budget_axioms = Vec::new();
        let gaps = String::from(stkcraft_compute_api::timeline::GAP_GROUP_THEOREM);
        let mut gaps_axioms = Vec::new();
        let pair = String::from(stkcraft_compute_api::timeline::PAIR_THEOREM);
        let mut pair_axioms = Vec::new();
        let touch = String::from("Stkcraft.pair_touch");
        let mut touch_axioms = Vec::new();
        let shift = String::from(stkcraft_compute_api::timeline::OFFSET_THEOREM);
        let mut shift_axioms = Vec::new();
        let extrema = String::from(stkcraft_compute_api::timeline::EXTREMA_THEOREM);
        let mut extrema_axioms = Vec::new();
        let gap_extrema = String::from(stkcraft_compute_api::timeline::GAP_EXTREMA_THEOREM);
        let mut gap_extrema_axioms = Vec::new();
        for (name, axioms) in registered
            .chain(custom)
            .chain(std::iter::once((&group, &mut group_axioms)))
            .chain(module_reports.iter_mut().map(|(name, axioms)| (&*name, axioms)))
            .chain(std::iter::once((&machine, &mut machine_axioms)))
            .chain(std::iter::once((&partition, &mut partition_axioms)))
            .chain(std::iter::once((&duration, &mut duration_axioms)))
            .chain(std::iter::once((&ordinal, &mut ordinal_axioms)))
            .chain(std::iter::once((&budget, &mut budget_axioms)))
            .chain(std::iter::once((&gaps, &mut gaps_axioms)))
            .chain(std::iter::once((&pair, &mut pair_axioms)))
            .chain(std::iter::once((&touch, &mut touch_axioms)))
            .chain(std::iter::once((&shift, &mut shift_axioms)))
            .chain(std::iter::once((&extrema, &mut extrema_axioms)))
            .chain(std::iter::once((&gap_extrema, &mut gap_extrema_axioms)))
            .chain(std::iter::once((&chain, &mut chain_axioms)))
            .chain(std::iter::once((&routing, &mut routing_axioms)))
            .chain(std::iter::once((&sampling, &mut sampling_axioms)))
            .chain(std::iter::once((&frame, &mut frame_axioms)))
            .chain(std::iter::once((&seam, &mut seam_axioms)))
            .chain(timelines.iter_mut().map(|p| (&p.theorem, &mut p.axioms)))
        {
            let line = lines.next().context("missing Lean audit output")?;
            let tail = line.strip_prefix(&format!("'{name}' ")).context("unexpected declaration in audit")?;
            *axioms = if tail == "does not depend on any axioms" {
                vec![]
            } else if name.starts_with("Stkcraft.partition_") && tail == "depends on axioms: [propext," {
                // Lean 4.7 wraps the axiom list for a digest-length name. Match
                // the exact continuation so extra declarations cannot be hidden.
                ensure!(lines.next() == Some(" Classical.choice,") && lines.next() == Some(" Quot.sound]"), "unexpected wrapped partition axioms");
                ALLOWED_AXIOMS.map(String::from).to_vec()
            } else {
                let list = tail.strip_prefix("depends on axioms: [").and_then(|s| s.strip_suffix(']')).context("unexpected axiom list")?;
                list.split(", ").map(String::from).collect()
            };
            ensure!(axioms.iter().all(|a| ALLOWED_AXIOMS.contains(&a.as_str())), "unapproved axiom in {name}");
        }
        ensure!(lines.next().is_none(), "extra Lean audit output");
        ensure!(partition_axioms == ALLOWED_AXIOMS, "unexpected partition axiom set");
        ensure!(duration_axioms == ALLOWED_AXIOMS, "unexpected duration selection axioms");
        ensure!(ordinal_axioms == ALLOWED_AXIOMS, "unexpected ordinal selection axioms");
        ensure!(budget_axioms == ALLOWED_AXIOMS, "unexpected ordinal partition axioms");
        ensure!(gaps_axioms == ALLOWED_AXIOMS, "unexpected gap grouping axioms");
        ensure!(pair_axioms == ["propext", "Quot.sound", "Classical.choice"], "unexpected difference axioms");
        ensure!(touch_axioms == ["propext", "Quot.sound"], "unexpected handoff axioms");
        ensure!(shift_axioms == ALLOWED_AXIOMS, "unexpected fixed offset axioms");
        ensure!(extrema_axioms == ALLOWED_AXIOMS, "unexpected interval extrema axioms");
        ensure!(gap_extrema_axioms == ["propext", "Quot.sound", "Classical.choice"], "unexpected internal gap axioms");
        ensure!(routing_axioms == ["propext", "Classical.choice", "Quot.sound"], "unexpected duration routing axioms");
        ensure!(sampling_axioms == ["Classical.choice", "propext", "Quot.sound"], "unexpected strand sampling axioms");
        ensure!(frame_axioms == ["propext", "Classical.choice", "Quot.sound"], "unexpected strand frame axioms");
        ensure!(seam_axioms == ["propext", "Classical.choice", "Quot.sound"], "unexpected map seam axioms");
        ensure!(chain_axioms == ["propext", "Quot.sound", "Classical.choice"], "unexpected chain axioms");
        Ok(machine_axioms)
    })
}

fn verify(
    root: &Path,
    library: &bundle::Sources,
    rows: &mut [ScopedProof],
    requests: &mut [kepler::Proposal],
    timelines: &mut [timeline::Proposal],
    pck: Option<&pck::Batch>,
) -> Result<Vec<String>> {
    audited!(
        "verify",
        serde_json::json!({"timelines":timelines.len(),"count":rows.len(),"requests":requests.len(),"mathlib":MATHLIB_REV,"source_count":library.len(),"pck":pck.is_some()}),
        {
            let mut staging = bundle::stage(&root.join("target"), library)?;
            let build = staging.path.clone();
            let formal = build.join("formal");
            // Only the operator provisions the trusted Lake cache, never the source provider.
            let packages = match std::env::var_os("STKCRAFT_LAKE_PACKAGES") {
                Some(path) => {
                    let path = std::path::PathBuf::from(path);
                    ensure!(path.is_absolute(), "Lake packages directory must be absolute");
                    path
                }
                None => root.join("formal/.lake/packages"),
            };
            let local = root.join("dist/lean-4.7.0/lean-4.7.0-windows/bin/lean.exe");
            let lean = if cfg!(windows) && local.is_file() { local } else { "lean".into() };
            let version = Command::new(&lean).current_dir(&formal).arg("--version").output().context("install the pinned Lean toolchain first")?;
            let banner = String::from_utf8(version.stdout)?;
            ensure!(
                version.status.success() && banner.contains(&format!("version {LEAN_VERSION},")) && banner.contains("6fce8f7d5cd1"),
                "unexpected Lean toolchain"
            );
            let mut paths = vec![build.clone()];
            let manifest: serde_json::Value = serde_json::from_str(library.get(MANIFEST).context("missing manifest")?)?;
            let mut names = BTreeSet::new();
            for package in manifest["packages"].as_array().context("missing packages")? {
                let name = package["name"].as_str().context("invalid package name")?;
                ensure!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && names.insert(name), "invalid dependency");
                let dir = packages.join(name);
                ensure!(dir.join(".git").exists(), "missing dependency {name}, prepare the pinned Lake cache first");
                let git = |args: &[&str]| Command::new("git").current_dir(&dir).args(args).output();
                let rev = git(&["rev-parse", "HEAD"])?;
                let status = git(&["status", "--porcelain", "--untracked-files=no"])?;
                ensure!(
                    rev.status.success()
                        && package["rev"] == String::from_utf8(rev.stdout)?.trim()
                        && status.status.success()
                        && status.stdout.is_empty(),
                    "changed dependency {name}"
                );
                paths.push(dir.join(".lake/build/lib"));
            }
            let path = std::env::join_paths(&paths)?;
            let mut audit_src = library.get("formal/Stkcraft.lean").context("missing package root")?.clone();
            let held_out = kepler::held_out()?;
            for p in held_out.iter().chain(requests.iter()) {
                audit_src.push_str(&p.lean);
            }
            for row in rows.iter() {
                audit_src.push_str(&format!("\n#print axioms {}\n", row.theorem));
                for c in row.certified_output.iter().chain(&row.additional_outputs) {
                    // Type-check the bit-derived claim independently of the declaration's name.
                    audit_src.push_str(&format!("example : {} := {}\n#print axioms {}\n", c.statement, c.theorem, c.theorem));
                }
            }
            for p in requests.iter() {
                let c = &p.cert;
                audit_src.push_str(&format!("example : {} := {}\n#print axioms {}\n", c.statement, c.theorem, c.theorem));
            }
            audit_src.push_str(TRANSITION_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.timeline_group\n");
            for (name, source) in modules::AUDITS {
                audit_src.push_str(source);
                audit_src.push_str(&format!("\n#print axioms {name}\n"));
            }
            audit_src.push_str(interval::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", interval::THEOREM));
            audit_src.push_str(partition::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", partition::THEOREM));
            audit_src.push_str(duration::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::DURATION_THEOREM));
            audit_src.push_str(ordinal::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::ORDINAL_THEOREM));
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::ORDINAL_PARTITION_THEOREM));
            audit_src.push_str(gaps::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::GAP_GROUP_THEOREM));
            audit_src.push_str(difference::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::PAIR_THEOREM));
            audit_src.push_str(PAIR_TOUCH);
            audit_src.push_str("\n#print axioms Stkcraft.pair_touch\n");
            audit_src.push_str(offset::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::OFFSET_THEOREM));
            audit_src.push_str(extrema::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::EXTREMA_THEOREM));
            audit_src.push_str(gap_extrema::MODEL);
            audit_src.push_str(&format!("\n#print axioms {}\n", stkcraft_compute_api::timeline::GAP_EXTREMA_THEOREM));
            audit_src.push_str(CHAIN_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.chain_access\n");
            audit_src.push_str(ROUTING_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.duration_routing\n");
            audit_src.push_str(SAMPLING_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.strand_sampling\n");
            audit_src.push_str(FRAME_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.strand_frame\n");
            audit_src.push_str(MAP_SEAM_PROOF);
            audit_src.push_str("\n#print axioms Stkcraft.strand_map_seam\n");
            for p in timelines.iter() {
                audit_src.push_str(&p.lean);
                audit_src.push_str(&format!("#print axioms {}\n", p.theorem));
            }
            let file = build.join("Audit.lean");
            fs::write(&file, audit_src)?;
            for module in ["Basic", "Scientific", "Kepler", "KeplerInterval", "Audit"] {
                let mut cmd = Command::new(&lean);
                cmd.current_dir(&formal).env("LEAN_PATH", &path).args(["-j2", "-DwarningAsError=true"]);
                // Binary64 imports the reviewed packed-word decoder. Resolve it only
                // after Scientific has compiled inside this fresh, pinned build.
                if module == "Audit" {
                    // Never run extra proof files from a supplied formula root.
                    // Each immutable geometry source is checked before and after Lean.
                    use std::io::{Read, Write};
                    let geo = build.join("GeoCalc");
                    fs::create_dir(&geo)?;
                    let compiler = || {
                        let mut command = Command::new(&lean);
                        command.current_dir(&formal).env("LEAN_PATH", &path).args(["-j2", "-DwarningAsError=true"]);
                        command
                    };
                    for input in geometry_proofs::INPUTS {
                        let source = geo.join(input.file);
                        input.check(input.bytes)?;
                        fs::File::create_new(&source)?.write_all(input.bytes)?;
                        let mut check = compiler();
                        if input.file == "Binary64.lean" || (input.file == "Decimal64.lean" && pck.is_some()) {
                            check.arg("-R").arg(&build).arg("-o").arg(source.with_extension("olean"));
                        }
                        let out = check.arg(&source).output()?;
                        let mut staged = Vec::new();
                        fs::File::open(&source)?.take(input.bytes.len() as u64 + 1).read_to_end(&mut staged)?;
                        input.check(&staged)?;
                        ensure!(out.status.success() && out.stderr.is_empty(), "Lean failed for {}", input.file);
                        input.audit(std::str::from_utf8(&out.stdout)?)?;
                    }
                    if let Some(batch) = pck {
                        batch.check(&mut compiler())?;
                    }
                    cmd.arg(&file);
                } else {
                    cmd.args(["-R", ".", "-o"]).arg(build.join(format!("Stkcraft/{module}.olean"))).arg(format!("Stkcraft/{module}.lean"));
                }
                let out = cmd.output()?;
                if !out.status.success() {
                    eprintln!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
                    anyhow::bail!("Lean failed for {module}");
                }
                if module == "Audit" {
                    ensure!(bundle::local(&build)? == *library, "staged proof inputs changed during audit");
                    let result = audit(rows, requests, timelines, &String::from_utf8(out.stdout)?)?;
                    staging.clean()?;
                    return Ok(result);
                }
            }
            anyhow::bail!("missing Lean audit module")
        }
    )
}

// Include the actual audit result in the drift check. Only verify() obtains it from Lean.
fn bind_audit(rows: &mut [ScopedProof], audited: &[ScopedProof]) -> Result<()> {
    audited!("bind_audit", serde_json::json!({"expected":rows.len(),"actual":audited.len()}), {
        ensure!(rows.len() == audited.len(), "missing audit rows");
        for (row, report) in rows.iter_mut().zip(audited) {
            ensure!(
                row.formula_id == report.formula_id
                    && row.theorem == report.theorem
                    && row.statement == report.statement
                    && row.scope == report.scope
                    && row.remaining == report.remaining
                    && row.lean_version == report.lean_version
                    && row.mathlib_rev == report.mathlib_rev
                    && report.axioms.len() <= ALLOWED_AXIOMS.len()
                    && report.axioms.iter().all(|a| ALLOWED_AXIOMS.contains(&a.as_str()))
                    && report.axioms.iter().collect::<BTreeSet<_>>().len() == report.axioms.len(),
                "untrusted audit"
            );
            row.axioms.clone_from(&report.axioms);
            let mut h = Sha256::new();
            ensure!(
                row.certified_output.is_some() == report.certified_output.is_some()
                    && row.additional_outputs.len() == report.additional_outputs.len(),
                "output count changed"
            );
            let expected = row.certified_output.iter_mut().chain(&mut row.additional_outputs);
            let actual = report.certified_output.iter().chain(&report.additional_outputs);
            for (c, actual) in expected.zip(actual) {
                ensure!(actual.axioms == ALLOWED_AXIOMS, "unexpected output proof axioms");
                c.axioms.clone_from(&actual.axioms);
                ensure!(c == actual, "output certificate changed");
                h.update(serde_json::to_vec(c)?);
            }
            h.update(row.inputs_sha256.as_bytes());
            h.update(serde_json::to_vec(&row.axioms)?);
            row.inputs_sha256 = format!("{:x}", h.finalize());
        }
        Ok(())
    })
}

/// Compare against independent, host-maintained records before compiling any
/// external source. An exporter cannot redefine the formulas or its own authority.
fn require_reviewed(rows: &[ScopedProof], recorded: &[ScopedProof]) -> Result<()> {
    audited!("require_reviewed", serde_json::json!({"claims":rows.len(),"records":recorded.len(),"mathlib":MATHLIB_REV}), {
        let mut current = rows.to_vec();
        bind_audit(&mut current, recorded)?;
        ensure!(current == recorded, "stale proof inputs, review the sources against the host evidence");
        Ok(())
    })
}

pub fn run(args: &[String]) -> super::Result<()> {
    let (provider, args) = match args {
        [flag, path, rest @ ..] if flag == "--provider" => (Some(Path::new(path)), rest),
        _ => (None, args),
    };
    let groups = args.first().is_some_and(|flag| flag == "--groups");
    let gap_extrema = args.first().is_some_and(|flag| flag == "--gap-extrema");
    let extrema = args.first().is_some_and(|flag| flag == "--extrema");
    let partition_only = args.first().is_some_and(|flag| flag == "--partition");
    let export = args.first().is_some_and(|flag| flag == "--export-bundle");
    audited!("run", serde_json::json!({"provider":provider.is_some(),"pck":args.first().is_some_and(|v|v=="--pck"),"export":export,"write":args==["--write-evidence"],"partition":partition_only,"groups":groups,"extrema":extrema,"gap_extrema":gap_extrema,"timeline":args.first().is_some_and(|v|v=="--timeline")}), {
        ensure!(provider.is_none_or(|p| p.is_dir() && args != ["--write-evidence"]), "a proof provider must be a directory and cannot replace host evidence");
        let pck_args = args.strip_prefix(&[String::from("--pck")]);
        let pck = pck_args.map(pck::Batch::load).transpose()?;
        let mut timelines=Vec::new();
        let mut grouping=None;
        let mut requests=match args {
            []=>vec![],
            [flag] if flag=="--write-evidence"=>vec![],
            [_,_] if export=>vec![],
            _ if pck.is_some()=>vec![],
            [flag,values @ ..] if flag=="--kepler"=>kepler::requests(values)?,
            [flag,values @ ..] if flag=="--timeline" || partition_only=>{timelines=timeline::requests(values,if partition_only {timeline::Scope::Partition} else {timeline::Scope::Timeline},None)?;vec![]},
            [_,values @ ..] if gap_extrema=>{timelines=timeline::requests(values,timeline::Scope::GapExtrema,None)?;vec![]},
            [_,values @ ..] if extrema=>{timelines=timeline::requests(values,timeline::Scope::Extrema,None)?;vec![]},
            [_,mode,threshold,values @ ..] if groups=>{
                grouping=Some(gaps::parse(mode,threshold)?);
                timelines=timeline::requests(values,timeline::Scope::Timeline,grouping)?;
                vec![]
            },
            _=>anyhow::bail!("usage: cargo xtask lean [--provider <reviewed-root>] [--write-evidence | --export-bundle <new.json> | --pck <file> <sha256> ... | --kepler <e> <mean_rad> <digits> ... | --timeline <file> <sha256> ... | --extrema <file> <sha256> ... | --gap-extrema <file> <sha256> ... | --partition <file> <sha256> ... | --groups <at-least|at-most> <ns> <file> <sha256> ...]"),
        };
        let root = super::repo_root();
        let load = || match provider {
            Some(path) => bundle::local(path),
            None => bundle::pinned(&stkcraft_mathlib::evidence::records()?),
        };
        let library = load()?;
        let mut rows = expected(&root, &library)?;
        if provider.is_some(){
            require_reviewed(&rows,&stkcraft_mathlib::evidence::records()?)?;
        }
        let binding=interval::inputs(&root)?;
        let model_axioms=verify(&root,&library,&mut rows,&mut requests,&mut timelines,pck.as_ref())?;
        ensure!(binding==interval::inputs(&root)?,"interval proof inputs changed during verification");
        let mut snapshot = rows.clone();
        for row in &mut snapshot {
            row.axioms.clear();
            for c in row.certified_output.iter_mut().chain(&mut row.additional_outputs) {c.axioms.clear();}
        }
        ensure!(library == load()? && expected(&root, &library)? == snapshot, "proof inputs changed during verification");
        bind_audit(&mut snapshot, &rows)?;
        let json = serde_json::to_string_pretty(&snapshot)? + "\n";
        let model=interval::record(&binding,&snapshot,&model_axioms)?;
        if args != ["--write-evidence"] {
            ensure!(source(&root, FILE)? == json, "stale evidence, run cargo xtask lean --write-evidence");
            interval::check_record(&model,&source(&root,interval::FILE)?)?;
        } else {
            fs::write(root.join(FILE), json)?;
            fs::write(root.join(interval::FILE),model)?;
        }
        if let (Some(batch), Some(inputs)) = (&pck, pck_args) {
            println!("{}",serde_json::to_string(&batch.report(inputs)?)?);
            return Ok(());
        }
        if let [flag,path] = args && flag=="--export-bundle" {
            let pin = bundle::write(Path::new(path),&library,&snapshot)?;
            println!("Scoped proof bundle SHA-256 {pin}");
        }
        if !timelines.is_empty(){
            let record=snapshot.iter().find(|p|p.formula_id=="access.interval.accumulate").context("missing duration record")?;
            let mut outputs=Vec::with_capacity(timelines.len());
            for p in timelines {
                let trusted=if partition_only {p.axioms==ALLOWED_AXIOMS} else {p.axioms.is_empty()};
                ensure!(p.output["formulaInputsSha256"]==record.inputs_sha256 && trusted,"unexpected timeline proof identity or axioms");
                let mut output=p.output;
                output["axioms"]=serde_json::json!(p.axioms);
                outputs.push(output);
            }
            let mut report=serde_json::json!({"formulaId":record.formula_id,"registeredInputsSha256":record.inputs_sha256,
                "leanVersion":LEAN_VERSION,"mathlibRev":MATHLIB_REV,"algorithmStatus":"unproved","scope":"reportedIntegerDurationsOnly",
                "timeScale":"TAI","unit":"ns","rustCorrespondence":"unverified","accuracy":"unverified","outputs":outputs});
            if report["outputs"].as_array().is_some_and(|items|items.iter().any(|v|v.get("ordinalSelection").is_some())) {
                report["scope"]="reportedIntegerDurationsAndDeclaredOrdinals".into();
            }
            if partition_only {
                report["scope"]="reportedAnyAndGapsOnly".into();
                report["boundary"]="[start,stop)".into();
                report["theorem"]=partition::THEOREM.into();
                report["proofSha256"]=stkcraft_mathlib::PARTITION_PROOF_SHA256.into();
                report["rustSourceSha256"]=stkcraft_mathlib::PARTITION_RUST_SHA256.into();
            }
            if report["outputs"].as_array().is_some_and(|items|items.iter().any(|v|v.get("gapExtrema").is_some())) {
                report["gapExtremaScope"]="positiveInternalGaps".into();
                report["gapExtremaTheorem"]=stkcraft_compute_api::timeline::GAP_EXTREMA_THEOREM.into();
            }
            if report["outputs"].as_array().is_some_and(|items|items.iter().any(|v|v.get("intervalExtrema").is_some())) {
                report["extremaScope"]="completeReportedIntegerListsOnly".into();
                report["extremaTheorem"]=stkcraft_compute_api::timeline::EXTREMA_THEOREM.into();
            }
            if let Some(rule)=grouping{
                use stkcraft_compute_api::timeline::{groups::GapRule,GAP_GROUP_THEOREM,GAP_GROUP_PROOF_SHA256,GAP_GROUP_RUST_SHA256};
                let (retain,t)=match rule {GapRule::KeepAtLeast(n)=>("at-least",n),GapRule::KeepAtMost(n)=>("at-most",n)};
                report["scope"]="reportedIntervalsAndGapGroups".into();
                report["gapRule"]=serde_json::json!({"retain":retain,"thresholdNs":t.to_string(),"ordinalHoles":"separate","durationFirst":true});
                report["theorem"]=GAP_GROUP_THEOREM.into();
                report["proofSha256"]=GAP_GROUP_PROOF_SHA256.into();
                report["rustSourceSha256"]=GAP_GROUP_RUST_SHA256.into();
            }
            if report["outputs"].as_array().is_some_and(|items|items.iter().any(|v|v.get("difference").is_some())) {
                // A batch may mix plain and paired archives. Scope each
                // extension to the files which actually carry that index.
                report["baseScope"]=report["scope"].clone();
                report["scope"]="reportedIntervalsAndDeclaredSourceDifferences".into();
                report["differenceScope"]="reportedIntegerSourceWindowsOnly".into();
                report["boundary"]="[start,stop)".into();
                report["differenceTheorem"]=stkcraft_compute_api::timeline::PAIR_THEOREM.into();
            }
            if report["outputs"].as_array().is_some_and(|items|items.iter().any(|v|v.get("fixedTimeOffset").is_some())) {
                report["offsetScope"]="reportedIntegerSourceSchedulesOnly".into();
                report["boundary"]="[start,stop)".into();
                report["offsetTheorem"]=stkcraft_compute_api::timeline::OFFSET_THEOREM.into();
            }
            println!("{report}");
            return Ok(());
        }
        if !requests.is_empty(){
            let row=snapshot.iter().find(|p|p.formula_id=="orbit.twobody.kepler").context("missing Kepler record")?;
            let mut outputs=Vec::with_capacity(requests.len());
            for p in requests {
                ensure!(p.cert.axioms==ALLOWED_AXIOMS,"unexpected local output proof axioms");
                outputs.push(serde_json::json!({"certificate":p.cert,"tripleAngleSteps":p.steps,"leanSource":p.lean,
                    "sourceSha256":format!("{:x}",Sha256::digest(p.lean.as_bytes()))}));
            }
            println!("{}",serde_json::json!({"formulaId":row.formula_id,"registeredInputsSha256":row.inputs_sha256,
                "leanVersion":LEAN_VERSION,"mathlibRev":MATHLIB_REV,"algorithmStatus":"unproved","scope":"signedPrincipalOutputsOnly","outputs":outputs}));
            return Ok(());
        }
        println!(
            "Lean {LEAN_VERSION}, mathlib {MATHLIB_REV}: {} scoped theorems plus Stkcraft.timeline_group, {}, Stkcraft.interval_u128, Stkcraft.timeline_partition, Stkcraft.duration_selection, Stkcraft.ordinal_selection, Stkcraft.ordinal_partition, Stkcraft.gap_groups, Stkcraft.pair_difference, Stkcraft.pair_touch, Stkcraft.fixed_time_offset, Stkcraft.interval_extrema, Stkcraft.gap_extrema, Stkcraft.chain_access, Stkcraft.duration_routing, Stkcraft.strand_sampling, Stkcraft.strand_frame and Stkcraft.strand_map_seam checked with axiom audit. {} exact output certificate(s). Whole algorithms remain unproved.",
            rows.len(), modules::AUDITS.map(|(name, _)| name).into_iter()
                .chain(geometry_proofs::INPUTS.iter().flat_map(|input| input.theorems.iter().copied())).collect::<Vec<_>>().join(", "),
            rows.iter().map(|r|usize::from(r.certified_output.is_some())+r.additional_outputs.len()).sum::<usize>()
        );
        Ok(())
    })
    .map_err(|e| format!("{e:#}"))
}

pub fn check(strict: bool, supplied: Option<(&Path, &str)>) -> super::Result<(usize, usize)> {
    audited!("check", serde_json::json!({"strict":strict,"bundle":supplied.is_some()}), {
        for input in geometry_proofs::INPUTS {
            input.check(input.bytes)?;
        }
        let root = super::repo_root();
        let registry = formulas::registry()?;
        let recorded=stkcraft_mathlib::evidence::records()?;
        let library = match supplied {
            Some((path,pin)) => bundle::read(path,pin,&recorded)?,
            None => bundle::pinned(&recorded)?,
        };
        require_reviewed(&expected(&root,&library)?,&recorded)?;
        let binding=interval::inputs(&root)?;
        let model=interval::record(&binding,&recorded,&ALLOWED_AXIOMS.map(String::from))?;
        interval::check_record(&model,&source(&root,interval::FILE)?)?;
        let pending = registry.iter().filter(|s| s.proof_status != stkcraft_mathlib::ProofStatus::Proved).count();
        // Return counts so a machine-readable caller never emits partial JSON or free text.
        // Local function coverage cannot certify algorithms outside these modules.
        if strict {
            ensure!(pending == 0, "{pending} registered algorithms still lack full refinement proofs. Public formula module bindings complete. Project inventory complete: {}.", stkcraft_mathlib::PROJECT_INVENTORY_COMPLETE);
            ensure!(stkcraft_mathlib::PROJECT_INVENTORY_COMPLETE, "Project-wide inventory is incomplete.");
        }
        Ok((registry.len(),pending))
    })
    .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_source_cannot_rewrite_evidence_or_start_lean_on_a_changed_declaration() {
        let root = crate::repo_root();
        let inputs = bundle::pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        let staged = bundle::stage(&root.join("target"), &inputs).unwrap();
        let provider = &staged.path;
        let dir = provider.to_str().unwrap().to_owned();
        let original = source(&root, FILE).unwrap();
        assert!(run(&["--provider".into(), dir.clone(), "--write-evidence".into()]).unwrap_err().contains("cannot replace"));
        let records = stkcraft_mathlib::evidence::records().unwrap();
        require_reviewed(&expected(&root, &inputs).unwrap(), &records).unwrap();
        let altered = format!("{}\n", inputs[SCIENCE]);
        fs::write(provider.join(SCIENCE), altered).unwrap();
        let export = provider.join("not-written.json");
        let args = ["--provider".into(), dir, "--export-bundle".into(), export.to_str().unwrap().to_owned()];
        assert!(run(&args).unwrap_err().contains("stale proof inputs"));
        assert!(!export.exists());
        assert_eq!(source(&root, FILE).unwrap(), original);
        drop(staged);
    }

    #[test]
    fn audit_identity_cannot_be_reassigned_or_double_count_an_axiom() {
        let rows = stkcraft_mathlib::evidence::records().unwrap();
        for field in ["formula", "scope", "statement", "remaining", "lean", "mathlib", "duplicate", "axiom"] {
            let mut other = rows.clone();
            match field {
                "formula" => other[0].formula_id = other[1].formula_id.clone(),
                "scope" => other[0].scope.clear(),
                "statement" => other[0].statement.push(' '),
                "remaining" => other[0].remaining.clear(),
                "lean" => other[0].lean_version.clear(),
                "mathlib" => other[0].mathlib_rev.clear(),
                "duplicate" => other[0].axioms = vec!["propext".into(), "propext".into()],
                _ => other[0].axioms.push("propext".into()),
            }
            assert!(bind_audit(&mut rows.clone(), &other).is_err(), "{field}");
        }
    }

    #[test]
    fn proof_rejects_ambiguous_or_unpinned_providers() {
        let lock = include_str!("../../Cargo.lock");
        let clock = "stkcraft-time";
        let adapter = format!("name = \"{clock}\"\nversion = \"{}\"", env!("CARGO_PKG_VERSION"));
        let normalized = lock.replace("\r\n", "\n");
        assert!(provider_identity(&normalized.replace(&adapter, "name = \"other\""), clock).is_err());
        assert!(provider_identity(&format!("{lock}\n[[package]]\n{adapter}\ndependencies = [\"stkcraft-modules\"]"), clock).is_err());
        assert!(provider_identity(&lock.replace(stkcraft_modules::releases::TIME_SHA256, &"0".repeat(64)), clock).is_err());
        for name in ["stkcraft-geocalc", "num-bigint", "num-integer", "num-traits", "chrono", clock] {
            let identity = provider_identity(lock, name).unwrap();
            let (package, checksum) = identity.split_once('#').unwrap();
            assert!(package.starts_with(&format!("{name}@")));
            assert_eq!(checksum.len(), 64);
            let extra = format!("\n[[package]]\nname = \"{name}\"\n");
            assert!(provider_identity(&format!("{lock}{extra}"), name).is_err());
            assert!(provider_identity(&extra, name).is_err());
            assert!(provider_identity(&lock.replace(checksum, "bad"), name).is_err());
            assert!(provider_identity(&lock.replace("registry+https://github.com/rust-lang/crates.io-index", "path"), name).is_err());
            assert!(provider_identity(&lock.replace(name, "other"), name).is_err());
        }
    }

    #[test]
    fn output_claim_binds_exact_dyadics_and_audits_the_additional_declaration() {
        assert_eq!(exact_dyadic(0.125_f64.to_bits()).unwrap(), "4503599627370496/36028797018963968");
        assert_eq!(exact_dyadic(0.25_f64.to_bits()).unwrap(), "4503599627370496/18014398509481984");
        for v in [-0.25, -0.0, 0., 0.125_f64.next_down(), 0.5, f64::NAN, f64::INFINITY] {
            assert!(exact_dyadic(v.to_bits()).is_err());
        }
        let root = super::super::repo_root();
        let mut rows = expected(&root, &bundle::pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap()).unwrap();
        rows.retain(|p| p.certified_output.is_some());
        assert_eq!(rows.len(), 1);
        let name = rows[0].theorem.clone();
        let single = format!("'{name}' depends on axioms: [propext, Classical.choice, Quot.sound]\n");
        assert!(audit(&mut rows, &mut [], &mut [], &single).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{single}'Stkcraft.kepler_00005' depends on axioms: [sorryAx]")).is_err());
        let mut report = format!("{single}'Stkcraft.kepler_00005' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        for c in &rows[0].additional_outputs {
            report.push_str(&format!("\n'{}' depends on axioms: [propext, Classical.choice, Quot.sound]", c.theorem));
        }
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.timeline_group' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.timeline_group' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.interval_file_epoch' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.interval_file_epoch' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.access_temporal' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.access_temporal' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.angle_access' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.angle_access' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.earth_lighting' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.earth_lighting' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.lighting_access' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.lighting_access' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_orbit_residual' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_orbit_residual' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_epoch' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_epoch' depends on axioms: [propext, Quot.sound]");
        report.push_str("\n'Stkcraft.module_lsk' depends on axioms: [propext, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_dut1' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_dut1' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_spk' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_spk' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_fold' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_fold' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_window' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_window' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_drag' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_drag' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_environment' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_environment' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_harmonic' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_harmonic' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_lunisolar' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_lunisolar' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_gfz' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_gfz' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_probes' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_probes' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_julian' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_julian' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_eop_support' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_eop_support' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.module_tle_epoch' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.module_tle_epoch' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.interval_u128' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.interval_u128' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.timeline_partition' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.timeline_partition' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.duration_selection' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.duration_selection' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.ordinal_selection' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.ordinal_selection' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.ordinal_partition' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.ordinal_partition' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.gap_groups' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.gap_groups' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.pair_difference' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.pair_difference' depends on axioms: [propext, Quot.sound, Classical.choice]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.pair_touch' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.pair_touch' depends on axioms: [propext, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.fixed_time_offset' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.fixed_time_offset' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.interval_extrema' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.interval_extrema' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.gap_extrema' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.gap_extrema' depends on axioms: [propext, Quot.sound, Classical.choice]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.chain_access' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.chain_access' depends on axioms: [propext, Quot.sound, Classical.choice]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.duration_routing' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.duration_routing' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.strand_sampling' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.strand_sampling' depends on axioms: [Classical.choice, propext, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.strand_frame' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.strand_frame' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_err());
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\n'Stkcraft.strand_map_seam' depends on axioms: [sorryAx]")).is_err());
        report.push_str("\n'Stkcraft.strand_map_seam' depends on axioms: [propext, Classical.choice, Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut [], &report).is_ok());
        for (name, _) in modules::AUDITS {
            let bad = report
                .lines()
                .map(|line| if line.starts_with(&format!("'{name}' ")) { format!("'{name}' depends on axioms: [sorryAx]") } else { line.to_owned() })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(audit(&mut rows, &mut [], &mut [], &bad).is_err(), "{name}");
        }
        assert!(audit(&mut rows, &mut [], &mut [], &format!("{report}\nextra")).is_err());
        let name = format!("Stkcraft.partition_{}", "a".repeat(64));
        let mut local = [timeline::Proposal { theorem: name.clone(), lean: String::new(), axioms: vec![], output: serde_json::Value::Null }];
        let wrapped = format!("{report}\n'{name}' depends on axioms: [propext,\n Classical.choice,\n Quot.sound]");
        assert!(audit(&mut rows, &mut [], &mut local, &wrapped).is_ok());
        assert_eq!(local[0].axioms, ALLOWED_AXIOMS);
        for changed in [
            wrapped.replace("\n Quot.sound]", "\n sorryAx]"),
            wrapped.replace("\n Classical.choice,", "\n extra\n Classical.choice,"),
            format!("{wrapped}\nextra"),
        ] {
            assert!(audit(&mut rows, &mut [], &mut local, &changed).is_err());
        }
        let mut changed = rows.clone();
        changed[0].additional_outputs.swap(0, 1);
        assert!(bind_audit(&mut rows, &changed).is_err());
        changed[0].additional_outputs.swap(0, 1);
        changed[0].certified_output.as_mut().unwrap().eccentric_rad_bits.push('1');
        assert!(bind_audit(&mut rows, &changed).is_err());
        changed[0].certified_output = None;
        assert!(bind_audit(&mut rows, &changed).is_err());
    }

    #[test]
    fn missing_substituted_and_untrusted_proofs_fail_closed() {
        assert!(gap_extrema::check_binding(&super::super::repo_root()).is_ok());
        assert!(gap_extrema::check_binding(std::path::Path::new("missing-gap-extrema-source")).is_err());
        assert!(extrema::check_binding(&super::super::repo_root()).is_ok());
        assert!(extrema::check_binding(std::path::Path::new("missing-extrema-implementation")).is_err());
        assert!(offset::check_binding(&super::super::repo_root()).is_ok());
        assert!(offset::check_binding(std::path::Path::new("missing-offset-implementation")).is_err());
        let mut specs = formulas::catalog().into_iter().map(|spec| (spec.id.clone(), spec)).collect::<BTreeMap<_, _>>();
        let inverse = specs.remove("frames.geodetic.inverse").unwrap();
        let failure = bindings(&super::super::repo_root(), &specs).unwrap_err().to_string();
        assert!(failure.contains("frames::ecef_to_geodetic"), "{failure}");
        specs.insert(inverse.id.clone(), inverse);
        specs.get_mut("orbit.twobody.kepler").unwrap().implementation.item = "missing".into();
        assert!(bindings(&super::super::repo_root(), &specs).is_err());
        let root = super::super::repo_root();
        let mut rows = expected(&root, &bundle::pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap()).unwrap();
        let row = &mut rows[..1];
        let name = row[0].theorem.clone();
        assert!(audit(row, &mut [], &mut [], "").is_err());
        assert!(audit(row, &mut [], &mut [], "'other' does not depend on any axioms").is_err());
        assert!(audit(row, &mut [], &mut [], &format!("'{name}' depends on axioms: [sorryAx]")).is_err());
        // The separate ordered audit test pins every expected module by name.
        // Keep this fixture focused on the substituted scientific statement.
        let module_fixtures =
            modules::AUDITS.iter().map(|(theorem, _)| format!("'{theorem}' depends on axioms: [propext, Quot.sound]")).collect::<Vec<_>>().join("\n");
        assert!(
            audit(
                row,
                &mut [],
                &mut [],
                &format!("'{name}' depends on axioms: [propext, Quot.sound]\n'Stkcraft.timeline_group' depends on axioms: [propext, Quot.sound]\n{module_fixtures}\n'Stkcraft.interval_u128' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.timeline_partition' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.duration_selection' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.ordinal_selection' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.ordinal_partition' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.gap_groups' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.pair_difference' depends on axioms: [propext, Quot.sound, Classical.choice]\n'Stkcraft.pair_touch' depends on axioms: [propext, Quot.sound]\n'Stkcraft.fixed_time_offset' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.interval_extrema' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.gap_extrema' depends on axioms: [propext, Quot.sound, Classical.choice]\n'Stkcraft.chain_access' depends on axioms: [propext, Quot.sound, Classical.choice]\n'Stkcraft.duration_routing' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.strand_sampling' depends on axioms: [Classical.choice, propext, Quot.sound]\n'Stkcraft.strand_frame' depends on axioms: [propext, Classical.choice, Quot.sound]\n'Stkcraft.strand_map_seam' depends on axioms: [propext, Classical.choice, Quot.sound]")
            )
            .is_ok()
        );
        let mut original = rows.clone();
        for c in rows.iter_mut().flat_map(|p| p.certified_output.iter_mut().chain(&mut p.additional_outputs)) {
            c.axioms = ALLOWED_AXIOMS.map(String::from).to_vec();
        }
        bind_audit(&mut original, &rows).unwrap();
        let mut altered = rows.clone();
        altered[0].axioms.clear();
        let mut changed = rows.clone();
        bind_audit(&mut changed, &altered).unwrap();
        assert_ne!(changed[0].inputs_sha256, original[0].inputs_sha256);
        assert!(bind_audit(&mut changed, &[]).is_err());
        assert!(check(false, None).is_ok());
        assert!(check(true, None).is_err());
        assert!(run(&["--bad".into()]).is_err());
    }
}
